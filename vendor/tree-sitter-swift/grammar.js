"use strict";
/*
 * MIT License
 *
 * Copyright (c) 2021 alex-pinkus
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in all
 * copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 * SOFTWARE.
 */
const PRECS = {
  multiplication: 11,
  addition: 10,
  infix_operations: 9,
  nil_coalescing: 8,
  check: 7,
  prefix_operations: 7,
  comparison: 6,
  postfix_operations: 6,
  equality: 5,
  conjunction: 4,
  disjunction: 3,
  block: 2,
  loop: 1,
  keypath: 1,
  parameter_pack: 1,
  control_transfer: 0,
  as: -1,
  tuple: -1,
  if: -1,
  switch: -1,
  do: -1,
  fully_open_range: -1,
  range: -1,
  navigation: 12,
  expr: -1,
  ty: -1,
  call: -2,
  ternary: -2,
  try: -2,
  call_suffix: -2,
  range_suffix: -2,
  ternary_binary_suffix: -2,
  await: -2,
  consume: -2,
  unsafe: -2,
  assignment: -3,
  comment: -3,
  lambda: -3,
  regex: -4,
};

const DYNAMIC_PRECS = {
  call: 1,
};

const DEC_DIGITS = token(sep1(/[0-9]+/, /_+/));
const HEX_DIGITS = token(sep1(/[0-9a-fA-F]+/, /_+/));
const OCT_DIGITS = token(sep1(/[0-7]+/, /_+/));
const BIN_DIGITS = token(sep1(/[01]+/, /_+/));
const COMPOUND_ASSIGNMENTS = ["+=", "-=", "*=", "/=", "%="];
const REAL_EXPONENT = token(seq(/[eE]/, optional(/[+-]/), DEC_DIGITS));
const HEX_REAL_EXPONENT = token(seq(/[pP]/, optional(/[+-]/), DEC_DIGITS));

const EMOJI = tree_sitter_version_supports_emoji();

const NON_LOWER_START = EMOJI
  ? String.raw`(_|[^a-z\P{XID_Start}]|[^0-9#*\P{Emoji}])`
  : String.raw`(_|[^a-z\P{XID_Start}])`;
const NON_LOWER_CONTINUE = EMOJI
  ? String.raw`([^a-z\P{XID_Continue}]|[$\p{Emoji}\x{200D}])`
  : String.raw`([^a-z\P{XID_Continue}]|\$)`;
const MODIFIER = EMOJI ? String.raw`(\p{EMod}|\x{FE0F}\x{20E3}?)?` : "";
const ID_TAIL = `${MODIFIER}(([a-z]|${NON_LOWER_CONTINUE})${MODIFIER})*`;
const LEXICAL_IDENTIFIER = new RegExp(`([a-z]|${NON_LOWER_START})${ID_TAIL}`);
const RESERVED_WORDS = (
  "as associatedtype break case catch class continue default defer deinit do " +
  "else enum extension fallthrough false fileprivate for func guard if import " +
  "in init inout internal is let nil operator precedencegroup private protocol " +
  "public rethrows return self static struct subscript super switch throw " +
  "throws true try typealias var where while each repeat"
).split(" ");
const TYPE_NAME = new RegExp(
  `(${NON_LOWER_START}|[a-z]+${NON_LOWER_CONTINUE})${ID_TAIL}|` +
    non_keyword_words(["", ...RESERVED_WORDS, "sending"])
);
const TYPE_NAME_WITHOUT_NONISOLATED = new RegExp(
  `(${NON_LOWER_START}|[a-z]+${NON_LOWER_CONTINUE})${ID_TAIL}|` +
    non_keyword_words(["", ...RESERVED_WORDS, "sending", "nonisolated"])
);

function non_keyword_words(words) {
  const letters = [...new Set(words.filter(Boolean).map((word) => word[0]))];
  const alternatives = letters.map((letter) => {
    const tails = words.filter((w) => w[0] === letter).map((w) => w.slice(1));
    return letter + non_keyword_words(tails);
  });
  const other = [..."abcdefghijklmnopqrstuvwxyz"]
    .filter((letter) => !letters.includes(letter))
    .join("");
  alternatives.push(`[${other}][a-z]*`);
  return `(${alternatives.join("|")})${words.includes("") ? "" : "?"}`;
}

module.exports = grammar({
  name: "swift",
  conflicts: ($) => [
    [$._nominal_reference, $.array_type],
    [$._nominal_reference],
    [$.user_type, $.array_type],
    [$.statements],
    [$._unary_expression, $._unsafe_comparison_condition],
    [$._attributed_macro_invocation, $._lambda_type_declaration, $._local_property_declaration, $._local_typealias_declaration, $._local_function_declaration, $._local_class_declaration, $._local_protocol_declaration, $.type_parameter_modifiers],
    [$._lambda_type_declaration, $._local_property_declaration, $._local_typealias_declaration, $._local_function_declaration, $._local_class_declaration, $._local_protocol_declaration, $.type_parameter_modifiers],
    [$._binary_expression, $._unsafe_condition_infix],
    [$._binary_expression, $._unsafe_condition_arithmetic_comparison],
    [$.tuple_type, $._optional_parenthesized_type],
    [$._tuple_pattern_item, $._unapplied_function_labels],
    // @Type(... could either be an annotation constructor invocation or an annotated expression
    [$.attribute],
    [$._attribute_argument],
    // Is `foo { ... }` a constructor invocation or function invocation?
    [$._simple_user_type, $.simple_identifier],
    [$._each_user_type, $.type_parameter_pack],
    [$._each_user_type],
    // To support nested types A.B not being interpreted as `(navigation_expression ... (type_identifier)) (navigation_suffix)`
    [$.user_type],
    [$._type_name, $._sending_user_type],
    [$._sending_user_type],
    [$._unannotated_type, $._sending_result_type],
    // How to tell the difference between Foo.bar(with:and:), and Foo.bar(with: smth, and: other)? You need GLR
    [$.value_argument],
    [$.key_path_expression],
    // { (foo, bar) ...
    [$._expression, $.lambda_parameter],
    [$._primary_expression, $.lambda_parameter],
    // (start: start, end: end)
    [$._tuple_type_item_identifier, $.tuple_expression],
    [$.tuple_type, $.tuple_expression],
    // After a `{` in a function or switch context, it's ambigous whether we're starting a set of local statements or
    // applying some modifiers to a capture or pattern.
    [$.modifiers],
    [$.modifiers, $._optional_body_modifiers],
    ...attributed_macro_conflicts($),
    // A directive after the opening brace can start a switch case list or a trailing closure.
    [$._unary_expression, $.switch_statement],
    // `+(...)` is ambigously either "call the function produced by a reference to the operator `+`" or "use the unary
    // operator `+` on the result of the parenthetical expression."
    [$._additive_operator, $._prefix_unary_operator],
    [$._referenceable_operator, $._prefix_unary_operator],
    [$._prefix_unary_operator, $.suppressed_constraint],
    // `{ [self, b, c] ...` could be a capture list or an array literal depending on what else happens.
    [$.capture_list_item, $._expression],
    [$._primary_expression, $.capture_list_item],
    // a ? b : c () could be calling c(), or it could be calling a function that's produced by the result of
    // `(a ? b : c)`. We have a small hack to force it to be the former of these by intentionally introducing a
    // conflict.
    [$.call_suffix, $.expr_hack_at_ternary_binary_call_suffix],
    // try {expression} is a bit magic and applies quite broadly: `try foo()` and `try foo { }` show that this is right
    // associative, and `try foo ? bar() : baz` even more so. But it doesn't always win: something like
    // `if try foo { } ...` should award its braces to the `if`. In order to make this actually happen, we need to parse
    // all the options and pick the best one that doesn't error out.
    [$.try_expression, $._unary_expression],
    [$.try_expression, $._expression],
    // `try await foo()!` is ambiguous between `(try await foo())!` and `try (await foo())!` until the postfix
    // operator is consumed; parse both and pick the survivor.
    [$.try_expression, $._primary_expression],
    // await {expression} has the same special cases as `try`.
    [$.await_expression, $._unary_expression],
    [$.await_expression, $._expression],
    // `await unsafe foo()!` is ambiguous between `(await unsafe foo())!` and `await (unsafe foo())!` until the
    // postfix operator is consumed, same as `try await foo()!` above.
    [$.await_expression, $._primary_expression],
    // consume {expression} has the same special cases as `try` and `await`.
    [$.consume_expression, $._unary_expression],
    [$.consume_expression, $._expression],
    // unsafe {expression} has the same special cases as `try`, `await`, and `consume`.
    [$.unsafe_expression, $._unary_expression],
    [$.unsafe_expression, $._expression],
    [$._expression, $._unsafe_comparison_operand],
    [$._expression, $._infix_pair_operand],
    [$._primary_expression, $._infix_pair_primary],
    // `unsafe try foo()!` / `unsafe await foo()!` have the same postfix-operator ambiguity as `try await foo()!`
    // above.
    [$.unsafe_expression, $._primary_expression],
    // In a computed property, when you see an @attribute, it's not yet clear if that's going to be for a
    // locally-declared class or a getter / setter specifier.
    [
      $._local_property_declaration,
      $._local_typealias_declaration,
      $._local_function_declaration,
      $._local_class_declaration,
      $._local_protocol_declaration,
      $.computed_getter,
      $.computed_modify,
      $.computed_setter,
    ],
    // Same computed-property ambiguity with a declaration-level modifier run competing, now
    // that modifier runs may span directives.
    [
      $._local_property_declaration,
      $._local_typealias_declaration,
      $._local_function_declaration,
      $._local_class_declaration,
      $._local_protocol_declaration,
      $.computed_getter,
      $.computed_modify,
      $.computed_setter,
      $.modifiers,
    ],
    [$._bodyless_function_declaration, $.property_modifier],
    [$.init_declaration, $.property_modifier],
    // Patterns, man
    [$._navigable_type_expression, $._case_pattern],
    [$._no_expr_pattern_already_bound, $._binding_pattern_no_expr],
    [$._binding_pattern_with_expr, $._range_bound_value],

    // On encountering a closure starting with `{ @Foo ...`, we don't yet know if that attribute applies to the closure
    // type or to a declaration within the closure. What a mess! We just have to hope that if we keep going, only one of
    // those will parse (because there will be an `in` or a `let`).
    [
      $._lambda_type_declaration,
      $._local_property_declaration,
      $._local_typealias_declaration,
      $._local_function_declaration,
      $._local_class_declaration,
      $._local_protocol_declaration,
    ],
    // The set above plus `modifiers`: a modifier run may span a directive, so a
    // declaration-level modifiers list competes in `{ @attr` states too.
    [
      $._lambda_type_declaration,
      $._local_property_declaration,
      $._local_typealias_declaration,
      $._local_function_declaration,
      $._local_class_declaration,
      $._local_protocol_declaration,
      $.modifiers,
    ],
    // `{ @attr package ...` after a switch subject: closure-type attributes compete with a
    // declaration-level modifier run.
    [$._lambda_type_declaration, $.modifiers],
    // `{ @attr mutating ...` in a computed property: accessors compete with a
    // declaration-level modifier run.
    [$.computed_getter, $.computed_modify, $.computed_setter, $.modifiers],
    // `{ @attr class ...` after a switch subject: local-declaration modifier runs compete
    // with a declaration-level modifier run.
    [
      $._local_property_declaration,
      $._local_typealias_declaration,
      $._local_function_declaration,
      $._local_class_declaration,
      $._local_protocol_declaration,
      $.modifiers,
    ],
    // NOTE: `[enum_class_body, modifiers]` lived here briefly; the generator flags it
    // unnecessary with `modifiers` in pinned-seq shape, so it is gone.

    // We want `foo() { }` to be treated as one function call, but we _also_ want `if foo() { ... }` to be treated as a
    // full if-statement. This means we have to treat it as a conflict rather than purely a left or right associative
    // construct, and let the parser realize that the second expression won't parse properly with the `{ ... }` as a
    // lambda.
    [$.constructor_suffix],
    [$.call_suffix],

    // `actor` is allowed to be an identifier, even though it is also a locally permitted declaration. If we encounter
    // it, the only way to know what it's meant to be is to keep going.
    [$._modifierless_class_declaration, $.property_modifier],
    [$._fn_call_lambda_arguments],

    // `borrowing` and `consuming` are legal as identifiers, but are also legal modifiers
    [$.parameter_modifiers],
    // After an attribute, `nonisolated` can name the type or start a function-type modifier.
    [$.type_modifiers],

    // These are keywords sometimes, but simple identifiers other times, and it just depends on the rest of their usage.
    [$._contextual_simple_identifier, $._modifierless_class_declaration],
    [$._contextual_simple_identifier, $.property_behavior_modifier],
    [$._contextual_simple_identifier, $.inheritance_modifier],
    [$._contextual_simple_identifier, $.ownership_modifier],
    [$._contextual_simple_identifier, $.parameter_modifier],
    [$._type_name, $.parameter_modifier],
    [$._type_name, $._sending_result_modifier],
    [$._contextual_simple_identifier, $.visibility_modifier],
    [$._contextual_simple_identifier, $._nonisolated_modifier],
    [$._contextual_simple_identifier, $._nonsending_modifier],
    [$._contextual_simple_identifier, $._nonisolated_modifier, $._nonsending_modifier],
    // `consume` is a contextual keyword: identifier in most positions, operator in `consume x`.
    [$._contextual_simple_identifier, $._consume_operator],
    // `unsafe` is a contextual keyword: identifier in most positions, operator in `unsafe x`.
    [$._contextual_simple_identifier, $._unsafe_operator],
    [$._contextual_simple_identifier, $._local_modifier],
  ],
  extras: ($) => [
    $.comment,
    $.multiline_comment,
    /\s+/, // Whitespace
  ],
  externals: ($) => [
    // Comments and raw strings are parsed in a custom scanner because they require us to carry forward state to
    // maintain symmetry. For instance, parsing a multiline comment requires us to increment a counter whenever we see
    // `/*`, and decrement it whenever we see `*/`. A standard grammar would only be able to exit the comment at the
    // first `*/` (like C does). Similarly, when you start a string with `##"`, you're required to include the same
    // number of `#` symbols to end it.
    $.multiline_comment,
    $.raw_str_part,
    $.raw_str_continuing_indicator,
    $.raw_str_end_part,
    // Because Swift doesn't have explicit semicolons, we also do some whitespace handling in a custom scanner. Line
    // breaks are _sometimes_ meaningful as the end of a statement: try to write `let foo: Foo let bar: Bar`, for
    // instance and the compiler will complain, but add either a newline or a semicolon and it's fine. We borrow the
    // idea from the Kotlin grammar that a newline is sometimes a "semicolon". By including `\n` in both `_semi` and
    // an anonymous `whitespace` extras, we _should_ be able to let the parser decide if a newline is meaningful. If the
    // parser sees something like `foo.bar(1\n)`, it knows that a "semicolon" would not be valid there, so it parses
    // that as whitespace. On the other hand, `let foo: Foo\n let bar: Bar` has a meaningful newline.
    // Unfortunately, we can't simply stop at that. There are some expressions and statements that remain valid if you
    // end them early, but are expected to be parsed across multiple lines. One particular nefarious example is a
    // function declaration, where you might have something like `func foo<A>(args: A) -> Foo throws where A: Hashable`.
    // This would still be a valid declaration even if it ended after the `)`, the `Foo`, or the `throws`, so a grammar
    // that simply interprets a newline as "sometimes a semi" would parse those incorrectly.
    // To solve that case, our custom scanner must do a bit of extra lookahead itself. If we're about to generate a
    // `_semi`, we advance a bit further to see if the next non-whitespace token would be one of these other operators.
    // If so, we ignore the `_semi` and just produce the operator; if not, we produce the `_semi` and let the rest of
    // the grammar sort it out. This isn't perfect, but it works well enough most of the time.
    $._implicit_semi,
    $._explicit_semi,
    // Every one of the below operators will suppress a `_semi` if we encounter it after a newline.
    $._arrow_operator_custom,
    $._dot_custom,
    $._conjunction_operator_custom,
    $._disjunction_operator_custom,
    $._nil_coalescing_operator_custom,
    $._double_optional_custom,
    $._eq_custom,
    $._eq_eq_custom,
    $._plus_then_ws,
    $._minus_then_ws,
    $._bang_custom,
    $._throws_keyword,
    $._rethrows_keyword,
    $.default_keyword,
    $.where_keyword,
    $["else"],
    $.catch_keyword,
    $._as_custom,
    $._as_quest_custom,
    $._as_bang_custom,
    $._async_keyword_custom,
    $._custom_operator,
    $._hash_symbol_custom,
    $._directive_if,
    $._directive_elseif,
    $._directive_else,
    $._directive_endif,

    // Fake operator that will never get triggered, but follows the sequence of characters for `try!`. Tracked by the
    // custom scanner so that it can avoid triggering `$.bang` for that case.
    $._fake_try_bang,
    $._spaced_import_dot_custom,
    $._import_path_comment,
    "\\(",
    $._oneline_regex_literal,
    $._multi_hash_regex,
    $._closure_label,
    $._star_then_ws,
    $._key_path_postfix_dot,
    $._custom_postfix,
    $._pair_infix,
  ],
  inline: ($) => [$._locally_permitted_modifiers],
  rules: {
    ////////////////////////////////
    // File Structure
    ////////////////////////////////
    source_file: ($) =>
      seq(
        optional($.shebang_line),
        optional(
          seq(
            $._top_level_statement,
            repeat(seq($._semi, $._top_level_statement)),
            optional($._semi)
          )
        )
      ),
    _semi: ($) => choice($._implicit_semi, $._explicit_semi),
    shebang_line: ($) => seq($._hash_symbol, "!", /[^\r\n]*/),
    ////////////////////////////////
    // Lexical Structure - https://docs.swift.org/swift-book/ReferenceManual/LexicalStructure.html
    ////////////////////////////////
    comment: ($) => token(prec(PRECS.comment, seq("//", /.*/))),
    // Identifiers
    simple_identifier: ($) => simple_identifier($._type_name),
    _type_name: ($) => choice($._non_sending_type_name, "sending"),
    _non_sending_type_name: ($) => choice(named_identifier($), /\$[0-9]+/),
    _trailing_closure_label: ($) => simple_identifier(choice(named_identifier($), "sending")),
    _nominal_type_name: ($) => choice($._type_name, "each"),
    // Keywords that were added after they were already legal as identifiers. `tree-sitter` will prefer exact matches
    // when parsing so unless we explicitly say that these are legal, the parser will interpret them as their keyword.
    _contextual_simple_identifier: ($) =>
      choice(...contextual_identifiers($), "nonisolated"),
    identifier: ($) => sep1($.simple_identifier, $._dot),
    // Literals
    _basic_literal: ($) =>
      choice(
        $.integer_literal,
        $.hex_literal,
        $.oct_literal,
        $.bin_literal,
        $.real_literal,
        $.boolean_literal,
        $._string_literal,
        $.regex_literal,
        $.nil_literal
      ),
    real_literal: ($) =>
      token(
        choice(
          seq(DEC_DIGITS, REAL_EXPONENT),
          seq(optional(DEC_DIGITS), ".", DEC_DIGITS, optional(REAL_EXPONENT)),
          seq(
            "0x",
            HEX_DIGITS,
            optional(seq(".", HEX_DIGITS)),
            HEX_REAL_EXPONENT
          )
        )
      ),
    integer_literal: ($) => token(seq(optional(/[1-9]/), DEC_DIGITS)),
    hex_literal: ($) => token(seq("0", /[xX]/, HEX_DIGITS)),
    oct_literal: ($) => token(seq("0", /[oO]/, OCT_DIGITS)),
    bin_literal: ($) => token(seq("0", /[bB]/, BIN_DIGITS)),
    boolean_literal: ($) => choice("true", "false"),
    nil_literal: ($) => "nil",
    // String literals
    _string_literal: ($) =>
      choice(
        $.line_string_literal,
        $.multi_line_string_literal,
        $.raw_string_literal
      ),
    line_string_literal: ($) =>
      seq(
        '"',
        repeat(choice(field("text", $._line_string_content), $._interpolation)),
        '"'
      ),
    _line_string_content: ($) => choice($.line_str_text, $.str_escaped_char),
    line_str_text: ($) => /[^\\"]+/,
    str_escaped_char: ($) =>
      choice($._escaped_identifier, $._uni_character_literal),
    _uni_character_literal: ($) => seq("\\", "u", /\{[0-9a-fA-F]+\}/),
    multi_line_string_literal: ($) =>
      seq(
        '"""',
        repeat(
          choice(field("text", $._multi_line_string_content), $._interpolation)
        ),
        '"""'
      ),
    raw_string_literal: ($) =>
      seq(
        repeat(
          seq(
            field("text", $.raw_str_part),
            field("interpolation", $.raw_str_interpolation),
            optional($.raw_str_continuing_indicator)
          )
        ),
        field("text", $.raw_str_end_part)
      ),
    raw_str_interpolation: ($) =>
      seq($.raw_str_interpolation_start, $._interpolation_contents, ")"),
    raw_str_interpolation_start: ($) => /\\#*\(/,
    _multi_line_string_content: ($) =>
      choice($.multi_line_str_text, $.str_escaped_char, '"'),
    _interpolation: ($) => seq("\\(", $._interpolation_contents, ")"),
    _interpolation_contents: ($) =>
      sep1Opt(
        field(
          "interpolation",
          alias($.value_argument, $.interpolated_expression)
        ),
        ","
      ),
    _escaped_identifier: ($) => /\\[0\\tnr"'\n]/,
    multi_line_str_text: ($) => /[^\\"]+/,
    // Based on https://gitlab.com/woolsweater/tree-sitter-swifter/-/blob/3d47c85bd47ce54cdf2023a9c0e01eb90adfcc1d/grammar.js#L1019
    // But required modifications to hit all of the cases in SE-354
    regex_literal: ($) =>
      choice(
        $._multi_hash_regex,
        $._extended_regex_literal,
        $._multiline_regex_literal,
        $._oneline_regex_literal
      ),

    _extended_regex_literal: ($) =>
      seq($._hash_symbol, /\/((\/[^#])|[^\n])+\/#/),

    _multiline_regex_literal: ($) =>
      // The closing `/#` may be indented, as it is in practice.
      seq($._hash_symbol, /\/\n/, /(\/[^#]|[^/])*?\n[ \t]*\/#/),

    _oneline_regex_literal: () => {
      const escaped = /\\[^\n]/;
      const edge = choice(/[^ \t\n/\\]/, escaped);
      return token(prec(PRECS.regex, seq(
        "/", edge, optional(seq(repeat(choice(/[^\n/\\]/, escaped)), edge)), "/"
      )));
    },
    ////////////////////////////////
    // Types - https://docs.swift.org/swift-book/ReferenceManual/Types.html
    ////////////////////////////////
    type_annotation: ($) =>
      seq(":", field("type", $._possibly_implicitly_unwrapped_type)),
    _possibly_implicitly_unwrapped_type: ($) =>
      seq($._type, optional(token.immediate("!"))),
    _type: ($) =>
      prec.right(
        PRECS.ty,
        seq(
          optional($.type_modifiers),
          field(
            "name",
            choice(
              $._unannotated_type,
              alias($._projected_pack, $.type_pack_expansion)
            )
          )
        )
      ),
    _unannotated_type: ($) => prec.right(PRECS.ty, type_choices($, $.user_type)),
    // The grammar just calls this whole thing a `type-identifier` but that's a bit confusing.
    module_selector: () => token(seq(choice(LEXICAL_IDENTIFIER, /`[^\r\n`]+`/), "::")),
    user_type: ($) => $._nominal_reference,
    _nominal_reference: ($) =>
      seq(
        optional(field("module", $.module_selector)),
        $._simple_user_type,
        repeat(seq($._dot, $._member_type))
      ),
    _member_type: ($) =>
      prec.right(
        PRECS.ty,
        seq(
          alias(choice($._nominal_type_name, "self"), $.type_identifier),
          optional($.type_arguments)
        )
      ),
    _simple_user_type: ($) =>
      prec.right(
        PRECS.ty,
        seq(
          alias($._type_name, $.type_identifier),
          optional($.type_arguments)
        )
      ),
    _each_user_type: ($) =>
      seq(
        prec.right(
          PRECS.ty,
          seq(alias("each", $.type_identifier), optional($.type_arguments))
        ),
        repeat(seq($._dot, $._member_type))
      ),
    _projected_pack: ($) =>
      prec.right(
        seq(
          "repeat",
          choice(
            alias($._parenthesized_pack_user_type, $.user_type),
            alias($._optional_pack_projection, $.optional_type)
          )
        )
      ),
    _optional_pack_projection: ($) =>
      prec.left(
        seq(
          field("wrapped", alias($._parenthesized_pack_user_type, $.user_type)),
          repeat1(
            choice(
              alias($._immediate_quest, "?"),
              alias($._double_optional, "??")
            )
          )
        )
      ),
    _parenthesized_pack_user_type: ($) =>
      prec.right(
        PRECS.ty,
        seq(
          $.tuple_type,
          repeat1(seq($._dot, $._member_type))
        )
      ),
    _inheritance_user_type: ($) =>
      seq(
        $._inheritance_simple_user_type,
        repeat(seq($._dot, $._member_type))
      ),
    _inheritance_simple_user_type: ($) =>
      prec.right(
        PRECS.ty,
        seq(
          alias($._inheritance_type_name, $.type_identifier),
          optional($.type_arguments)
        )
      ),
    _inheritance_type_name: ($) =>
      choice($._inheritance_non_sending_type_name, "sending"),
    _inheritance_non_sending_type_name: ($) =>
      choice(
        TYPE_NAME_WITHOUT_NONISOLATED,
        /`[^\r\n`]+`/,
        /\$[0-9]+/,
        token(seq("$", LEXICAL_IDENTIFIER)),
        ...contextual_identifiers($)
      ),
    _each_composition: ($) =>
      prec.left(
        seq(
          alias($._each_user_type, $.user_type),
          repeat1(seq("&", prec.right(named_type_operand($))))
        )
      ),
    tuple_type: ($) =>
      choice(
        seq(
          "(",
          optional(sep1Opt(field("element", $.tuple_type_item), ",")),
          ")"
        ),
        alias($._parenthesized_type, $.tuple_type_item)
      ),
    tuple_type_item: ($) =>
      prec(
        PRECS.expr,
        seq(
          optional($._tuple_type_item_identifier),
          optional($.parameter_modifiers),
          field("type", choice($._type, $.wildcard_pattern))
        )
      ),
    _tuple_type_item_identifier: ($) =>
      prec(
        PRECS.expr,
        seq(
          choice(
            field("name", $.simple_identifier),
            seq(
              $.wildcard_pattern,
              optional(field("name", $.simple_identifier))
            )
          ),
          ":"
        )
      ),
    function_type: ($) =>
      seq(
        field("params", $.tuple_type),
        optional($._async_keyword),
        optional(choice($.throws_clause, $.throws)),
        $._arrow_operator,
        choice(
          field("return_type", $._type),
          seq(
            alias($._sending_result_modifier, $.parameter_modifiers),
            field("return_type", $._sending_result_type)
          )
        )
      ),
    _sending_result_modifier: ($) => alias("sending", $.parameter_modifier),
    _sending_result_type: ($) =>
      prec.right(
        PRECS.ty,
        seq(
          optional($.type_modifiers),
          field("name", type_choices($, alias($._sending_user_type, $.user_type)))
        )
      ),
    _sending_user_type: ($) =>
      seq(
        alias($._non_sending_type_name, $.type_identifier),
        optional($.type_arguments),
        repeat(seq($._dot, $._member_type))
      ),
    array_type: ($) =>
      choice(
        seq("[", field("element", $._type), "]"),
        seq(
          "[",
          field("count", choice($.integer_literal, $.simple_identifier)),
          "of",
          field("element", $._type),
          "]"
        ),
        seq(
          "[",
          "(",
          field("count", alias($._simple_user_type, $.simple_identifier)),
          ")",
          "of",
          field("element", $._type),
          "]"
        )
      ),
    dictionary_type: ($) =>
      seq("[", field("key", $._type), ":", field("value", $._type), "]"),
    optional_type: ($) =>
      prec.left(
        seq(
          field(
            "wrapped",
            choice(
              $.user_type,
              $.tuple_type,
              $.array_type,
              $.dictionary_type,
              $.bracket_qualified_type
            )
          ),
          repeat1(
            choice(
              alias($._immediate_quest, "?"),
              // The scanner keeps an immediate `??` type suffix distinct from a
              // nil-coalescing operator that follows whitespace.
              alias($._double_optional, "??")
            )
          )
        )
      ),
    metatype: ($) => seq($._unannotated_type, ".", choice("Type", "Protocol")),
    // `[Element].Index` and `[Key: Value].Index` are equivalent to
    // `Array<Element>.Index` and `Dictionary<Key, Value>.Index`. The grammar
    // already models `Array<T>.Index` via `user_type` (nested identifiers via
    // `_dot`), but the bracket-literal form needs its own rule. Narrow the
    // left-hand side to just the two bracket forms to avoid conflicts with
    // tuple types, parameter packs, and other constructs.
    bracket_qualified_type: ($) =>
      prec.left(
        PRECS.ty,
        seq(
          choice($.array_type, $.dictionary_type),
          repeat1(
            seq(
              ".",
              alias(choice($._nominal_type_name, "self"), $.type_identifier)
            )
          )
        )
      ),
    _quest: ($) => "?",
    _immediate_quest: ($) => token.immediate("?"),
    opaque_type: ($) => prec.right(seq("some", quantified_type_operand($))),
    existential_type: ($) => prec.right(seq("any", quantified_type_operand($))),
    type_parameter_pack: ($) => prec.left(seq("each", $._unannotated_type)),
    type_pack_expansion: ($) => prec.left(seq("repeat", $._unannotated_type)),
    protocol_composition_type: ($) =>
      prec.left(
        seq(
          $._unannotated_type,
          repeat1(seq("&", prec.right(named_type_operand($))))
        )
      ),
    suppressed_constraint: ($) =>
      prec.right(
        seq(
          "~",
          field("suppressed", alias($._nominal_type_name, $.type_identifier))
        )
      ),
    ////////////////////////////////
    // Expressions - https://docs.swift.org/swift-book/ReferenceManual/Expressions.html
    ////////////////////////////////
    _expression: ($) => expression($, $._primary_expression, $._expression),
    // Unary expressions
    _unary_expression: ($) =>
      choice(
        $.postfix_expression,
        $.call_expression,
        alias($._module_value, $.simple_identifier),
        $.macro_invocation,
        $.constructor_expression,
        $.navigation_expression,
        $.prefix_expression,
        $.as_expression,
        $.selector_expression,
        $.open_start_range_expression,
        $.open_end_range_expression,
        $.directive,
        $.diagnostic
      ),
    postfix_expression: ($) =>
      prec.left(
        PRECS.postfix_operations,
        seq(
          field("target", $._expression),
          field("operation", $._postfix_unary_operator)
        )
      ),
    constructor_expression: ($) =>
      prec(
        PRECS.call,
        seq(
          field(
            "constructed_type",
            choice($.array_type, $.dictionary_type, $.user_type)
          ),
          $.constructor_suffix
        )
      ),
    // Function types are navigation targets, not general parenthesized expressions.
    _parenthesized_type: ($) =>
      seq(
        "(",
        field(
          "element",
          choice($.opaque_type, $.existential_type, $.dictionary_type)
        ),
        ")"
      ),
    _optional_parenthesized_type: ($) => seq($._parenthesized_type, alias($._immediate_quest, "?")),
    navigation_expression: ($) =>
      prec.left(
        PRECS.navigation,
        seq(
          field(
            "target",
            choice(
              $._navigable_type_expression,
              $._expression,
              $._parenthesized_type,
              alias($._optional_parenthesized_type, $.optional_type),
              alias($._parenthesized_function_type, $.tuple_type)
            )
          ),
          field("suffix", $.navigation_suffix)
        )
      ),
    _parenthesized_function_type: ($) =>
      seq("(", optional($.type_modifiers), field("element", $.function_type), ")"),
    _navigable_type_expression: ($) =>
      choice($.user_type, $.array_type, $.dictionary_type),
    open_start_range_expression: ($) =>
      prec.right(
        PRECS.range,
        seq(
          $._range_operator,
          prec.right(PRECS.range_suffix, field("end", $._expression))
        )
      ),
    _range_operator: ($) =>
      choice($._open_ended_range_operator, $._three_dot_operator),
    open_end_range_expression: ($) =>
      prec.right(
        PRECS.range,
        seq(field("start", $._expression), $._three_dot_operator)
      ),
    prefix_expression: ($) =>
      prec.left(
        PRECS.prefix_operations,
        choice(
          seq(
            field("operation", $._prefix_unary_operator),
            field(
              "target",
              choice(
                $._expression,
                alias(choice("async", "if", "switch"), $._expression)
              )
            )
          ),
          seq(
            field("operation", $._dot),
            field("target", alias(choice("await", "try"), $.simple_identifier))
          )
        )
      ),
    as_expression: ($) =>
      prec.left(
        PRECS.as,
        seq(field("expr", $._expression), $.as_operator, field("type", $._type))
      ),
    selector_expression: ($) =>
      seq(
        $._hash_symbol,
        "selector",
        "(",
        optional(choice("getter:", "setter:")),
        $._expression,
        ")"
      ),
    // Binary expressions
    _binary_expression: ($) =>
      choice(
        $.multiplicative_expression,
        $.additive_expression,
        $.range_expression,
        $.infix_expression,
        $.nil_coalescing_expression,
        $.check_expression,
        $.equality_expression,
        $.comparison_expression,
        $.conjunction_expression,
        $.disjunction_expression,
        $.bitwise_operation
      ),
    multiplicative_expression: ($) =>
      prec.left(
        PRECS.multiplication,
        seq(
          field("lhs", $._expression),
          field("op", $._multiplicative_operator),
          field("rhs", $._expression)
        )
      ),
    additive_expression: ($) =>
      prec.left(
        PRECS.addition,
        seq(
          field("lhs", $._expression),
          field("op", $._additive_operator),
          field("rhs", $._expression)
        )
      ),
    range_expression: ($) =>
      prec.right(
        PRECS.range,
        seq(
          field("start", $._expression),
          field("op", $._range_operator),
          field("end", $._expr_hack_at_ternary_binary_suffix)
        )
      ),
    infix_expression: ($) =>
      choice(
        prec.left(
          PRECS.infix_operations,
          seq(
            field("lhs", $._expression),
            field("op", $.custom_operator),
            field("rhs", $._expr_hack_at_ternary_binary_suffix)
          )
        ),
        prec.left(
          PRECS.infix_operations,
          seq(
            field("lhs", $._expression),
            field("op", alias($._pair_infix, $.custom_operator)),
            field("rhs", $._infix_pair_operand)
          )
        )
      ),
    nil_coalescing_expression: ($) =>
      prec.right(
        PRECS.nil_coalescing,
        seq(
          field("value", $._expression),
          $._nil_coalescing_operator,
          field("if_nil", $._expr_hack_at_ternary_binary_suffix)
        )
      ),
    check_expression: ($) =>
      prec.left(
        PRECS.check,
        seq(
          field("target", $._expression),
          field("op", $._is_operator),
          field("type", $._type)
        )
      ),
    comparison_expression: ($) =>
      prec.left(
        seq(
          field("lhs", $._expression),
          field("op", $._comparison_operator),
          field("rhs", $._expr_hack_at_ternary_binary_suffix)
        )
      ),
    equality_expression: ($) =>
      prec.left(
        PRECS.equality,
        seq(
          field("lhs", $._expression),
          field("op", $._equality_operator),
          field("rhs", $._expr_hack_at_ternary_binary_suffix)
        )
      ),
    conjunction_expression: ($) =>
      prec.left(
        PRECS.conjunction,
        seq(
          field("lhs", $._expression),
          field("op", $._conjunction_operator),
          field("rhs", $._expr_hack_at_ternary_binary_suffix)
        )
      ),
    disjunction_expression: ($) =>
      prec.left(
        PRECS.disjunction,
        seq(
          field("lhs", $._expression),
          field("op", $._disjunction_operator),
          field("rhs", $._expr_hack_at_ternary_binary_suffix)
        )
      ),
    bitwise_operation: ($) =>
      prec.left(
        seq(
          field("lhs", $._expression),
          field("op", $._bitwise_binary_operator),
          field("rhs", $._expr_hack_at_ternary_binary_suffix)
        )
      ),
    custom_operator: ($) => choice(token(/[\/]+[*]+/), $._custom_operator),
    // Suffixes
    navigation_suffix: ($) =>
      seq(
        $._dot,
        field("suffix", choice($.simple_identifier, $.integer_literal))
      ),
    call_suffix: ($) =>
      prec(
        PRECS.call_suffix,
        choice(
          $.value_arguments,
          prec.dynamic(-1, $._fn_call_lambda_arguments), // Prefer to treat `foo() { }` as one call not two
          seq($.value_arguments, $._fn_call_lambda_arguments)
        )
      ),
    constructor_suffix: ($) =>
      prec(
        PRECS.call_suffix,
        choice(
          alias($._constructor_value_arguments, $.value_arguments),
          prec.dynamic(-1, $._fn_call_lambda_arguments), // As above
          seq(
            alias($._constructor_value_arguments, $.value_arguments),
            $._fn_call_lambda_arguments
          )
        )
      ),
    _constructor_value_arguments: ($) =>
      seq("(", optional(sep1Opt($.value_argument, ",")), ")"),
    _fn_call_lambda_arguments: ($) =>
      sep1($.lambda_literal, seq(field("name", alias($._trailing_closure_label, $.simple_identifier)), ":")),
    type_arguments: ($) =>
      prec.left(
        prec.dynamic(
          1,
          seq("<", sep1Opt(choice($._type, $.integer_literal), ","), ">")
        )
      ),
    value_arguments: ($) =>
      seq(
        choice(
          seq("(", optional(sep1Opt($.value_argument, ",")), ")"),
          seq("[", optional(sep1Opt($.value_argument, ",")), "]")
        )
      ),
    value_argument_label: ($) =>
      prec.left(
        choice(
          $.simple_identifier,
          // We don't rely on $._contextual_simple_identifier here because
          // these don't usually fall into that category.
          alias("if", $.simple_identifier),
          alias("switch", $.simple_identifier)
        )
      ),
    value_argument: ($) =>
      prec.left(
        seq(
          optional($.type_modifiers),
          choice(
            repeat1(
              seq(field("reference_specifier", $.value_argument_label), ":")
            ),
            seq(
              optional(seq(field("name", $.value_argument_label), ":")),
              field("value", $._expression)
            )
          )
        )
      ),
    try_expression: ($) =>
      prec.right(
        PRECS["try"],
        seq(
          $.try_operator,
          field(
            "expr",
            choice(
              // Prefer direct calls, e.g. `try foo()`, over indirect like `try a ? b() : c`. This allows us to have
              // left associativity for the direct calls, which is technically wrong but is the only way to resolve the
              // ambiguity of `if foo { ... }` in the correct direction.
              prec.right(-2, $._expression),
              prec.left(0, $._binary_expression),
              prec.left(0, $.call_expression),
              // Also special-case `try await foo()`: without this, the `await_expression` is only reachable through
              // the low-precedence `_expression` branch, so `if let x = try await foo() { ... }` resolves the `{` as
              // a trailing closure on `foo()` instead of the if-body.
              prec.left(0, $.await_expression),
              // Also special-case `try unsafe foo()`, for the same reason as `try await foo()` above.
              prec.left(0, $.unsafe_expression),
              // Similarly special case the ternary expression, where `try` may come earlier than it is actually needed.
              // When the parser just encounters some identifier after a `try`, it should prefer the `call_expression` (so
              // this should be lower in priority than that), but when we encounter an ambiguous expression that might be
              // either `try (foo() ? ...)` or `(try foo()) ? ...`, we should prefer the former. We accomplish that by
              // giving it a _static precedence_ of -1 but a _dynamic precedence_ of 1.
              prec.dynamic(1, prec.left(-1, $.ternary_expression))
            )
          )
        )
      ),
    await_expression: ($) =>
      prec.right(
        PRECS.await,
        seq(
          $._await_operator,
          field(
            "expr",
            choice(
              // Prefer direct calls over indirect (same as with `try`).
              prec.right(-2, $._expression),
              prec.left(0, $.call_expression),
              // Also special-case `await unsafe foo()`, for the same reason as `try await foo()` above.
              prec.left(0, $.unsafe_expression),
              // Special case ternary to `await` the whole thing (same as with `try`).
              prec.dynamic(1, prec.left(-1, $.ternary_expression))
            )
          )
        )
      ),
    _await_operator: ($) => alias("await", "await"),
    consume_expression: ($) =>
      prec.right(
        PRECS.consume,
        seq(
          $._consume_operator,
          field(
            "expr",
            choice(
              // Prefer direct calls over indirect (same as with `try`).
              prec.right(-2, $._expression),
              prec.left(0, $.call_expression),
              // Special case ternary to `consume` the whole thing (same as with `try`).
              prec.dynamic(1, prec.left(-1, $.ternary_expression))
            )
          )
        )
      ),
    _consume_operator: ($) =>
      choice(alias("consume", "consume"), alias("copy", "copy")),
    // `unsafe` marks an expression as containing unsafe constructs, e.g. `unsafe someBuffer[i]`. Composes with `try`
    // and `await` in either order, exactly like a Swift 6.2 strict-memory-safety `unsafe` expression: `try unsafe
    // f()`, `unsafe try f()`, `await unsafe f()`, and `try await unsafe f()` all keep the real callee intact.
    unsafe_expression: ($) =>
      prec.right(
        PRECS.unsafe,
        seq(
          $._unsafe_operator,
          field(
            "expr",
            choice(
              // Prefer direct calls over indirect (same as with `try`/`consume`).
              prec.right(-2, $._expression),
              prec.left(0, $.call_expression),
              // Also special-case `unsafe try foo()` and `unsafe await foo()`, for the same reason `try` special-cases
              // `await`: without this, `try_expression`/`await_expression` are only reachable through the
              // low-precedence `_expression` branch, which loses to trailing-closure ambiguity.
              prec.left(0, $.try_expression),
              prec.left(0, $.await_expression),
              // Special case ternary to `unsafe` the whole thing (same as with `try`).
              prec.dynamic(1, prec.left(-1, $.ternary_expression))
            )
          )
        )
      ),
    _unsafe_operator: ($) => alias("unsafe", "unsafe"),
    ternary_expression: ($) =>
      prec.right(
        PRECS.ternary,
        seq(
          field("condition", $._expression),
          $._quest,
          field("if_true", $._expression),
          ":",
          field("if_false", $._expr_hack_at_ternary_binary_suffix)
        )
      ),
    _expr_hack_at_ternary_binary_suffix: ($) =>
      prec.left(
        PRECS.ternary_binary_suffix,
        choice(
          $._expression,
          alias($.expr_hack_at_ternary_binary_call, $.call_expression)
        )
      ),
    expr_hack_at_ternary_binary_call: ($) =>
      seq(
        $._expression,
        alias($.expr_hack_at_ternary_binary_call_suffix, $.call_suffix)
      ),
    expr_hack_at_ternary_binary_call_suffix: ($) =>
      prec(PRECS.call_suffix, $.value_arguments),
    _module_value: ($) =>
      seq(field("module", $.module_selector), $.simple_identifier),
    call_expression: ($) =>
      prec(
        PRECS.call,
        prec.dynamic(DYNAMIC_PRECS.call, seq($._expression, $.call_suffix))
      ),
    macro_invocation: ($) =>
      prec.right(
        PRECS.call,
        prec.dynamic(
          DYNAMIC_PRECS.call,
          seq(
            $._hash_symbol,
            $.simple_identifier,
            optional(alias($._macro_arguments, $.type_parameters)),
            // A freestanding macro may take no arguments at all: `#isolation`
            optional($.call_suffix)
          )
        )
      ),
    _macro_arguments: ($) =>
      seq("<", sep1Opt(alias($._macro_type_argument, $.type_parameter), ","), ">"),
    _macro_type_argument: ($) =>
      choice(
        seq($._nominal_reference, optional($._immediate_quest)),
        $.dictionary_type,
        $.array_type,
        $.bracket_qualified_type,
        $.tuple_type,
        $.function_type,
        seq(
          choice($.array_type, $.dictionary_type, $.bracket_qualified_type, $.tuple_type),
          repeat1(choice(alias($._immediate_quest, "?"), alias($._double_optional, "??")))
        )
      ),
    _attributed_macro_invocation: ($) =>
      seq($.attribute, choice($.macro_invocation, $._attributed_macro_invocation)),
    // `()` (Void value) parses as an empty `tuple_expression` (explicit empty choice
    // below). A token("()") instead hijacks type-position parens (`() -> Void`).
    _primary_expression: ($) => primary_expression($, $._referenceable_operator),
    _infix_pair_operand: ($) => expression($, $._infix_pair_primary, $._infix_pair_operand),
    _infix_pair_primary: ($) => primary_expression($),
    // `()` is a value of type Void (`let x = ()`, `return ()`, `f(())`). The empty case
    // is an explicit choice so the non-empty path matches upstream exactly.
    tuple_expression: ($) =>
      choice(
        seq("(", ")"),
        prec.right(
          PRECS.tuple,
          seq(
            "(",
            sep1Opt(
              seq(
                optional(seq(field("name", $.simple_identifier), ":")),
                field("value", $._expression)
              ),
              ","
            ),
            ")"
          )
        )
      ),
    array_literal: ($) =>
      seq("[", optional(sep1Opt(field("element", $._expression), ",")), "]"),
    dictionary_literal: ($) =>
      seq(
        "[",
        choice(":", sep1Opt($._dictionary_literal_item, ",")),
        optional(","),
        "]"
      ),
    _dictionary_literal_item: ($) =>
      seq(field("key", $._expression), ":", field("value", $._expression)),
    special_literal: ($) =>
      seq(
        $._hash_symbol,
        choice(
          "file",
          "fileID",
          "filePath",
          "line",
          "column",
          "function",
          "dsohandle"
        )
      ),
    playground_literal: ($) =>
      seq(
        $._hash_symbol,
        choice("colorLiteral", "fileLiteral", "imageLiteral"),
        "(",
        sep1Opt(seq($.simple_identifier, ":", $._expression), ","),
        ")"
      ),
    lambda_literal: ($) =>
      prec.left(
        PRECS.lambda,
        seq(
          choice("{", "^{"),
          optional($._lambda_type_declaration),
          optional($.statements),
          "}"
        )
      ),
    _lambda_type_declaration: ($) =>
      seq(
        repeat($.attribute),
        prec(PRECS.expr, optional(field("captures", $.capture_list))),
        optional(field("type", $.lambda_function_type)),
        "in"
      ),
    capture_list: ($) => seq("[", sep1Opt($.capture_list_item, ","), "]"),
    capture_list_item: ($) =>
      choice(
        field("name", $.self_expression),
        prec(
          PRECS.expr,
          seq(
            optional($.ownership_modifier),
            field("name", $.simple_identifier),
            optional(seq($._equal_sign, field("value", $._expression)))
          )
        )
      ),
    lambda_function_type: ($) =>
      prec(
        PRECS.expr,
        seq(
          choice(
            alias($._shorthand_parameters, $.lambda_function_type_parameters),
            seq("(", optional($.lambda_function_type_parameters), ")")
          ),
          optional($._async_keyword),
          optional(choice($.throws_clause, $.throws)),
          optional(
            seq(
              $._arrow_operator,
              optional($.parameter_modifiers),
              field("return_type", $._possibly_implicitly_unwrapped_type)
            )
          )
        )
      ),
    _shorthand_parameters: ($) =>
      sep1(alias($._shorthand_parameter, $.lambda_parameter), ","),
    _shorthand_parameter: ($) =>
      prec(
        PRECS.expr,
        field("name", alias($._nominal_type_name, $.simple_identifier))
      ),
    lambda_function_type_parameters: ($) => sep1Opt($.lambda_parameter, ","),
    lambda_parameter: ($) =>
      seq(
        choice(
          $.self_expression,
          prec(PRECS.expr, field("name", $.simple_identifier)),
          prec(
            PRECS.expr,
            seq(
              optional(field("external_name", alias($._closure_label, $.simple_identifier))),
              field("name", choice($.simple_identifier, $.self_expression)),
              ":",
              optional($.parameter_modifiers),
              field("type", $._possibly_implicitly_unwrapped_type)
            )
          )
        )
      ),
    self_expression: ($) => "self",
    super_expression: ($) => seq("super"),
    _else_options: ($) => choice($._block, $.if_statement),
    if_statement: ($) =>
      prec.right(
        PRECS["if"],
        seq(
          "if",
          $._block_conditions,
          $._block,
          optional(seq($["else"], $._else_options))
        )
      ),
    _block_conditions: ($) =>
      seq(
        repeat(seq(field("condition", $._if_condition_sequence_item), ",")),
        field(
          "condition",
          choice(
            $._if_condition_sequence_item,
            alias($._unsafe_comparison_condition, $.unsafe_expression)
          )
        )
      ),
    _unsafe_comparison_condition: ($) =>
      prec.dynamic(
        -1,
        seq(
          $._unsafe_operator,
          field(
            "expr",
            choice(
              $._unsafe_condition_boolean_expression,
              $.simple_identifier,
              $.prefix_expression,
              alias($._unsafe_navigation, $.navigation_expression),
              alias($._unsafe_operand_disjunction, $.disjunction_expression)
            )
          )
        )
      ),
    _unsafe_condition_infix: ($) =>
      seq(
        field("lhs", $._unsafe_comparison_operand),
        field("op", $.custom_operator),
        field("rhs", choice($._unsafe_comparison_operand, $.additive_expression))
      ),
    _unsafe_condition_equality: ($) =>
      seq(
        field("lhs", $._unsafe_comparison_operand),
        field("op", $._equality_operator),
        field("rhs", $._unsafe_comparison_operand)
      ),
    _unsafe_condition_comparison: ($) =>
      seq(
        field("lhs", $._unsafe_comparison_operand),
        field("op", $._comparison_operator),
        field("rhs", $._unsafe_comparison_operand)
      ),
    _unsafe_condition_arithmetic_comparison: ($) =>
      seq(
        field(
          "lhs",
          choice(
            $.additive_expression,
            alias($._unsafe_condition_infix, $.infix_expression)
          )
        ),
        field("op", choice($._comparison_operator, $.custom_operator)),
        field("rhs", $._unsafe_comparison_operand)
      ),
    _unsafe_condition_conjunction: ($) =>
      prec.left(
        PRECS.conjunction,
        seq(
          field("lhs", $._unsafe_condition_boolean_expression),
          field("op", $._conjunction_operator),
          field("rhs", choice($._unsafe_condition_boolean_expression, $.call_expression))
        )
      ),
    _unsafe_operand_disjunction: ($) =>
      seq(
        field("lhs", $._unsafe_comparison_operand),
        field("op", $._disjunction_operator),
        field("rhs", $._unsafe_comparison_operand)
      ),
    _unsafe_condition_disjunction: ($) =>
      prec.left(
        PRECS.disjunction,
        seq(
          field("lhs", $._unsafe_condition_boolean_expression),
          field("op", $._disjunction_operator),
          field("rhs", $._unsafe_condition_boolean_expression)
        )
      ),
    _unsafe_condition_boolean_expression: ($) =>
      choice(
        alias($._unsafe_condition_conjunction, $.conjunction_expression),
        alias($._unsafe_condition_disjunction, $.disjunction_expression),
        alias($._unsafe_condition_infix, $.infix_expression),
        alias($._unsafe_condition_equality, $.equality_expression),
        alias($._unsafe_condition_comparison, $.comparison_expression),
        alias($._unsafe_condition_arithmetic_comparison, $.comparison_expression)
      ),
    _unsafe_comparison_operand: ($) =>
      prec(
        PRECS.expr,
        choice($.simple_identifier, $._primary_expression, $._unary_expression)
      ),
    _if_condition_sequence_item: ($) =>
      choice($._if_let_binding, $._expression, $.availability_condition),
    _if_binding_initializer: ($) =>
      choice(
        $._expression,
        alias($.for_statement_unsafe, $.unsafe_expression),
        alias($._if_binding_try, $.try_expression),
        alias($._if_binding_await, $.await_expression),
        alias($._if_binding_try_await, $.try_expression)
      ),
    _if_binding_try: ($) =>
      prec(PRECS.block, seq($.try_operator, field("expr", choice($.simple_identifier, $.navigation_expression)))),
    _if_binding_await: ($) =>
      prec(PRECS.block, seq($._await_operator, field("expr", choice($.simple_identifier, $.navigation_expression)))),
    _if_binding_try_await: ($) =>
      prec(
        PRECS.block,
        seq($.try_operator, field("expr", alias($._if_binding_await, $.await_expression)))
      ),
    _if_let_binding: ($) =>
      seq(
        choice(
          seq(
            $._binding_kind_and_pattern,
            optional($.type_annotation),
            optional(seq($._equal_sign, $._if_binding_initializer))
          ),
          seq(
            "case",
            choice($._binding_pattern_no_expr, $._string_literal),
            optional($.type_annotation),
            $._equal_sign,
            $._if_binding_initializer
          )
        ),
        optional($.where_clause)
      ),
    guard_statement: ($) =>
      prec.right(
        PRECS["if"],
        seq(
          "guard",
          sep1(field("condition", $._if_condition_sequence_item), ","),
          $["else"],
          $._block
        )
      ),
    switch_statement: ($) =>
      prec.right(
        PRECS["switch"],
        seq(
          "switch",
          field(
            "expr",
            choice(
              $._expression,
              alias($._switch_bare_consume_subject, $.consume_expression),
              alias($._switch_bare_unsafe_subject, $.unsafe_expression),
              alias($._switch_bare_await_subject, $.await_expression),
              alias($._switch_bare_try_await_subject, $.try_expression)
            )
          ),
          "{",
          // Only leading directives lack a case's statement list. Allowing a
          // directive after every entry suppresses the newline before any '#'.
          repeat(seq($.directive, optional($._semi))),
          repeat($.switch_entry),
          "}"
        )
      ),
    _switch_bare_consume_subject: ($) =>
      prec(
        PRECS.block,
        seq(
          $._consume_operator,
          field("expr", choice($.simple_identifier, $.self_expression))
        )
      ),
    _switch_bare_unsafe_subject: ($) => prec(PRECS.block, seq($._unsafe_operator, field("expr", choice($.simple_identifier, $.self_expression, alias($._unsafe_navigation, $.navigation_expression))))),
    _switch_bare_await_subject: ($) => prec(PRECS.block, seq($._await_operator, field("expr", choice($.simple_identifier, $.self_expression)))),
    _switch_bare_try_await_subject: ($) => prec(PRECS.block, seq($.try_operator, field("expr", alias($._switch_bare_await_subject, $.await_expression)))),
    _unsafe_navigation: ($) => prec.left(PRECS.navigation, seq(field("target", choice($.simple_identifier, $.self_expression, alias($._unsafe_navigation, $.navigation_expression))), field("suffix", $.navigation_suffix))),
    switch_entry: ($) =>
      seq(
        optional(alias($.type_parameter_modifiers, $.modifiers)),
        choice(
          seq(
            "case",
            sep1(
              seq(
                $.switch_pattern,
                optional(seq($.where_keyword, $._expression))
              ),
              ","
            )
          ),
          $.default_keyword
        ),
        ":",
        $.statements
      ),
    switch_pattern: ($) => alias($._binding_pattern_with_expr, $.pattern),
    do_statement: ($) =>
      prec.right(
        PRECS["do"],
        seq(
          "do",
          optional(choice($.throws_clause, $.throws)),
          $._block,
          repeat($.catch_block)
        )
      ),
    catch_block: ($) =>
      seq(
        $.catch_keyword,
        optional(
          choice(
            $.where_clause,
            sep1(
              seq(
                field("error", alias($._binding_pattern_no_expr, $.pattern)),
                optional($.where_clause)
              ),
              ","
            )
          )
        ),
        $._block
      ),
    where_clause: ($) => prec.left(seq($.where_keyword, $._expression)),
    key_path_expression: ($) =>
      prec(
        PRECS.keypath,
        choice(
          seq(
            "\\",
            optional(
              seq(
                choice($._simple_user_type, $.array_type, $.dictionary_type),
                optional(alias($._immediate_quest, "?"))
              )
            ),
            choice(
              repeat(seq(choice(".", alias($._key_path_postfix_dot, ".")), $._key_path_component)),
              seq($._dot, $._key_path_subscript_component)
            )
          ),
          seq(
            alias(token(prec(PRECS.regex, "/")), "/"),
            $._simple_user_type,
            repeat1(seq(".", $.simple_identifier))
          )
        )
      ),
    _key_path_subscript_component: ($) =>
      prec.right(
        seq(
          $._key_path_subscript,
          repeat(
            choice(
              alias(token.immediate("!"), $.bang),
              alias($._immediate_quest, "?"),
              $._key_path_subscript
            )
          )
        )
      ),
    _key_path_subscript: ($) =>
      seq(
        token.immediate("["),
        optional(sep1Opt(alias($._key_path_argument, $.value_argument), ",")),
        "]"
      ),
    _key_path_argument: ($) =>
      seq(
        optional(seq(field("name", $.value_argument_label), ":")),
        field("value", $._expression)
      ),
    key_path_string_expression: ($) =>
      prec.left(seq($._hash_symbol, "keyPath", "(", $._expression, ")")),
    _key_path_component: ($) =>
      prec.left(
        choice(
          seq($.simple_identifier, repeat($._key_path_postfixes)),
          repeat1($._key_path_postfixes)
        )
      ),
    _key_path_postfixes: ($) =>
      choice(
        "?",
        $.bang,
        "self",
        seq("[", optional(sep1($.value_argument, ",")), "]")
      ),
    try_operator: ($) =>
      prec.right(
        seq("try", choice(optional($._try_operator_type), $._fake_try_bang))
      ),
    _try_operator_type: ($) =>
      choice(token.immediate("!"), token.immediate("?")),
    _assignment_and_operator: ($) =>
      choice(...COMPOUND_ASSIGNMENTS, $._equal_sign),
    _equality_operator: ($) => choice("!=", "!==", $._eq_eq, "==="),
    _comparison_operator: ($) => choice("<", ">", "<=", ">="),
    _three_dot_operator: ($) => alias("...", "..."), // Weird alias to satisfy highlight queries
    _open_ended_range_operator: ($) => alias("..<", "..<"),
    _is_operator: ($) => "is",
    _additive_operator: ($) =>
      choice(
        alias($._plus_then_ws, "+"),
        alias($._minus_then_ws, "-"),
        "+",
        "-"
      ),
    // The `/` operator conflicts with a regex literal (which itself appears to conflict with a
    // comment, for some reason), so we must give it equivalent token precedence.
    _multiplicative_operator: ($) =>
      choice(alias($._star_then_ws, "*"), "*", alias(token(prec(PRECS.regex, "/")), "/"), "%"),
    as_operator: ($) => choice($._as, $._as_quest, $._as_bang),
    _prefix_unary_operator: ($) =>
      choice(
        "~",
        prec.right(choice("++", "--", "-", "+", $.bang, "&", $._dot, $.custom_operator))
      ),
    _bitwise_binary_operator: ($) => choice("&", "|", "^", "<<", ">>"),
    _postfix_unary_operator: ($) =>
      choice("++", "--", alias(token.immediate("!"), $.bang), alias($._custom_postfix, $.custom_operator)),
    directly_assignable_expression: ($) => $._expression,

    ////////////////////////////////
    // Statements - https://docs.swift.org/swift-book/ReferenceManual/Statements.html
    ////////////////////////////////
    statements: ($) =>
      seq(
        $._local_statement,
        repeat(seq($._semi, $._local_statement)),
        optional($._semi)
      ),
    _local_statement: ($) =>
      choice(
        alias("fallthrough", $.simple_identifier),
        $._attributed_macro_invocation,
        $._expression,
        $._local_declaration,
        $._labeled_statement,
        $.control_transfer_statement
      ),
    _top_level_statement: ($) =>
      choice(
        $._attributed_macro_invocation,
        $._expression,
        $._global_declaration,
        $._labeled_statement,
        $._throw_statement
      ),
    _block: ($) => prec(PRECS.block, seq("{", optional($.statements), "}")),
    _labeled_statement: ($) =>
      seq(
        optional($.statement_label),
        choice(
          $.for_statement,
          $.while_statement,
          $.repeat_while_statement,
          $.do_statement,
          $.if_statement,
          $.guard_statement,
          $.switch_statement
        )
      ),
    statement_label: ($) => token(/[a-zA-Z_][a-zA-Z_0-9]*:/),
    for_statement: ($) =>
      prec(
        PRECS.loop,
        seq(
          "for",
          optional($.try_operator),
          optional($._await_operator),
          optional($._unsafe_operator),
          field("item", alias($._binding_pattern_no_expr, $.pattern)),
          optional($.type_annotation),
          "in",
          field("collection", $._for_statement_collection),
          optional($.where_clause),
          $._block
        )
      ),
    _for_statement_collection: ($) =>
      // If this expression has "await" or "unsafe", this triggers some special-cased logic to prefer function calls.
      // We prefer the opposite, though, since function calls may contain trailing code blocks, which are undesirable
      // here.
      //
      // To fix that, we simply undo the special casing by defining our own `await_expression`/`unsafe_expression`.
      choice(
        $._expression,
        alias($.for_statement_try, $.try_expression),
        alias($.for_statement_await, $.await_expression),
        alias($._open_range_collection, $.open_end_range_expression),
        alias($.for_statement_unsafe, $.unsafe_expression)
      ),
    _open_range_collection: ($) =>
      prec(PRECS.block, seq(field("start", $._expression), $._three_dot_operator)),
    for_statement_await: ($) => seq($._await_operator, field("expr", $._expression)),
    for_statement_try: ($) => seq($.try_operator, field("expr", $._expression)),
    for_statement_unsafe: ($) => seq($._unsafe_operator, field("expr", $._expression)),

    while_statement: ($) =>
      prec(
        PRECS.loop,
        seq(
          "while",
          $._block_conditions,
          "{",
          optional($.statements),
          "}"
        )
      ),
    repeat_while_statement: ($) =>
      prec(
        PRECS.loop,
        seq(
          "repeat",
          "{",
          optional($.statements),
          "}",
          // Make sure we make it to the `while` before assuming this is a parameter pack.
          repeat($._implicit_semi),
          "while",
          sep1(field("condition", $._if_condition_sequence_item), ",")
        )
      ),
    control_transfer_statement: ($) =>
      choice(
        prec.right(PRECS.control_transfer, $._throw_statement),
        prec.right(
          PRECS.control_transfer,
          seq(
            $._optionally_valueful_control_keyword,
            field("result", optional($._expression))
          )
        )
      ),
    _throw_statement: ($) => seq($.throw_keyword, $._expression),
    throw_keyword: ($) => "throw",
    _optionally_valueful_control_keyword: ($) =>
      choice("return", "continue", "break", "yield"),
    discard_statement: ($) =>
      prec.right(PRECS.consume, seq($._discard_operator, $.self_expression)),
    _discard_operator: ($) => alias("discard", "discard"),
    assignment: ($) =>
      prec.left(
        PRECS.assignment,
        seq(
          field("target", $.directly_assignable_expression),
          field("operator", $._assignment_and_operator),
          field("result", $._expression)
        )
      ),
    value_parameter_pack: ($) =>
      prec.left(PRECS.parameter_pack, seq("each", $._expression)),
    value_pack_expansion: ($) =>
      prec.left(PRECS.parameter_pack, seq("repeat", $._expression)),
    availability_condition: ($) =>
      seq(
        $._hash_symbol,
        choice("available", "unavailable"),
        "(",
        sep1Opt($._availability_argument, ","),
        ")"
      ),
    _availability_argument: ($) =>
      choice(seq($.identifier, sep1($.integer_literal, ".")), "*"),
    ////////////////////////////////
    // Declarations - https://docs.swift.org/swift-book/ReferenceManual/Declarations.html
    ////////////////////////////////
    _global_declaration: ($) =>
      choice(
        $.import_declaration,
        $.property_declaration,
        $.typealias_declaration,
        $.function_declaration,
        $.init_declaration,
        $.class_declaration,
        $.protocol_declaration,
        $.operator_declaration,
        $.precedence_group_declaration,
        $.macro_declaration
      ),
    _type_level_declaration: ($) =>
      choice(
        $.import_declaration,
        $.property_declaration,
        $.typealias_declaration,
        $.function_declaration,
        $.init_declaration,
        $.class_declaration,
        $.protocol_declaration,
        $.deinit_declaration,
        $.subscript_declaration,
        $.operator_declaration,
        $.precedence_group_declaration
      ),
    _local_declaration: ($) =>
      choice(
        alias($._local_property_declaration, $.property_declaration),
        alias($._local_typealias_declaration, $.typealias_declaration),
        alias($._local_function_declaration, $.function_declaration),
        alias($._local_class_declaration, $.class_declaration),
        alias($._local_protocol_declaration, $.protocol_declaration)
      ),
    _local_property_declaration: ($) =>
      seq(
        optional($._local_modifier),
        optional($._locally_permitted_modifiers),
        $._modifierless_property_declaration
      ),
    _local_typealias_declaration: ($) =>
      seq(
        optional($._locally_permitted_modifiers),
        $._modifierless_typealias_declaration
      ),
    _local_function_declaration: ($) =>
      seq(
        optional($._locally_permitted_modifiers),
        $._modifierless_function_declaration
      ),
    _local_class_declaration: ($) =>
      seq(
        optional($._locally_permitted_modifiers),
        $._modifierless_class_declaration
      ),
    _local_protocol_declaration: ($) =>
      seq(
        optional($._locally_permitted_modifiers),
        $._protocol_header_and_body
      ),
    import_declaration: ($) =>
      seq(
        optional($.modifiers),
        "import",
        choice(
          seq(optional($._import_kind), $.identifier),
          seq("func", alias($._function_import_path, $.identifier))
        )
      ),
    _import_kind: ($) =>
      choice(
        "typealias",
        "struct",
        "class",
        "enum",
        "protocol",
        "let",
        "var"
      ),
    _function_import_path: ($) =>
      seq(
        sep1($.simple_identifier, choice($._dot, $._spaced_import_dot)),
        optional(seq($._spaced_import_dot, $.imported_operator))
      ),
    _spaced_import_dot: ($) =>
      seq(
        optional(alias($._import_path_comment, $.multiline_comment)),
        alias($._spaced_import_dot_custom, ".")
      ),
    imported_operator: ($) =>
      choice(operator_name($, choice(...COMPOUND_ASSIGNMENTS)), $._range_operator),
    protocol_property_declaration: ($) =>
      prec.right(
        seq(
          optional($.modifiers),
          field("name", alias($._binding_kind_and_pattern, $.pattern)),
          optional($.type_annotation),
          optional($.type_constraints),
          $.protocol_property_requirements
        )
      ),
    // Protocols may require ownership accessors (`subscript(i: Index) -> Element { borrow mutate }`).
    protocol_property_requirements: ($) =>
      seq(
        "{",
        repeat(
          seq(
            accessor_attributes($),
            choice(
              $.getter_specifier,
              $.setter_specifier,
              $.borrow_specifier,
              $.mutate_specifier
            )
          )
        ),
        "}"
      ),
    property_declaration: ($) =>
      seq(
        optional(choice($.modifiers, alias($._optional_body_modifiers, $.modifiers))),
        $._modifierless_property_declaration
      ),
    _modifierless_property_declaration: ($) =>
      prec.right(
        seq(
          $._possibly_async_binding_pattern_kind,
          sep1($._single_modifierless_property_declaration, ",")
        )
      ),
    _single_modifierless_property_declaration: ($) =>
      prec.left(
        seq(
          field("name", alias($._no_expr_pattern_already_bound, $.pattern)),
          optional($.type_annotation),
          optional($.type_constraints),
          optional(
            choice(
              $._expression_with_willset_didset,
              $._expression_without_willset_didset,
              $.willset_didset_block,
              field("computed_value", $.computed_property)
            )
          )
        )
      ),
    _expression_with_willset_didset: ($) =>
      prec.dynamic(
        1,
        seq(
          $._equal_sign,
          field("value", $._expression),
          $.willset_didset_block
        )
      ),
    _expression_without_willset_didset: ($) =>
      seq($._equal_sign, field("value", $._expression)),
    willset_didset_block: ($) =>
      choice(
        seq("{", $.willset_clause, optional($.didset_clause), "}"),
        seq("{", $.didset_clause, optional($.willset_clause), "}")
      ),
    willset_clause: ($) =>
      seq(
        optional($.modifiers),
        "willSet",
        optional(seq("(", $.simple_identifier, ")")),
        $._block
      ),
    didset_clause: ($) =>
      seq(
        optional($.modifiers),
        "didSet",
        optional(seq("(", $.simple_identifier, ")")),
        $._block
      ),
    typealias_declaration: ($) =>
      seq(optional($.modifiers), $._modifierless_typealias_declaration),
    _modifierless_typealias_declaration: ($) =>
      seq(
        "typealias",
        field("name", alias($._nominal_type_name, $.type_identifier)),
        optional($.type_parameters),
        $._equal_sign,
        field("value", $._type),
        // `typealias RangeType<Bound> = Range<Bound> where Bound: Strideable, ...`
        optional($.type_constraints)
      ),
    function_declaration: ($) =>
      prec.right(
        choice(
          seq($._bodyless_function_declaration, field("body", $.function_body)),
          seq(
            alias($._optional_body_modifiers, $.modifiers),
            $._modifierless_function_declaration_no_body,
            optional(field("body", $.function_body))
          )
        )
      ),
    _modifierless_function_declaration: ($) =>
      prec.right(
        seq(
          $._modifierless_function_declaration_no_body,
          field("body", $.function_body)
        )
      ),
    _bodyless_function_declaration: ($) =>
      seq(
        optional($.modifiers),
        optional("class"), // XXX: This should be possible in non-last position, but that creates parsing ambiguity
        $._modifierless_function_declaration_no_body
      ),
    _modifierless_function_declaration_no_body: ($) =>
      function_signature($, $._function_value_parameters),
    abi_function_signature: ($) =>
      choice(
        seq(
          optional(choice("mutating", "nonmutating", "consuming", "borrowing", "__consuming", "static", "class", $._nonisolated_modifier)),
          function_signature($, abi_parameters($))
        ),
        seq(
          field("name", "init"),
          optional(choice($._quest, $.bang)),
          optional($.type_parameters),
          abi_parameters($),
          optional($._async_keyword),
          optional(choice($.throws_clause, $.throws)),
          optional($.type_constraints)
        ),
        seq(
          optional(choice("static", "class")),
          choice("var", "let"),
          field("name", alias($._no_expr_pattern_already_bound, $.pattern)),
          $.type_annotation,
          optional($.type_constraints)
        )
      ),
    function_body: ($) => $._block,
    macro_declaration: ($) =>
      seq(
        $._macro_head,
        $.simple_identifier,
        optional($.type_parameters),
        $._macro_signature,
        optional(field("definition", $.macro_definition)),
        optional($.type_constraints)
      ),
    _macro_head: ($) => seq(optional($.modifiers), "macro"),
    _macro_signature: ($) =>
      seq(
        $._function_value_parameters,
        optional(seq($._arrow_operator, $._unannotated_type))
      ),
    macro_definition: ($) =>
      seq(
        $._equal_sign,
        field("body", choice($._expression, $.external_macro_definition))
      ),

    external_macro_definition: ($) =>
      seq($._hash_symbol, "externalMacro", $.value_arguments),

    class_declaration: ($) =>
      seq(optional($.modifiers), $._modifierless_class_declaration),
    _modifierless_class_declaration: ($) =>
      prec.right(
        choice(
          seq(
            field("declaration_kind", choice("class", "struct", "actor")),
            field("name", alias($._nominal_type_name, $.type_identifier)),
            optional($.type_parameters),
            optional(seq(":", $._inheritance_specifiers)),
            optional($.type_constraints),
            field("body", $.class_body)
          ),
          seq(
            field("declaration_kind", "extension"),
            field("name", $._unannotated_type),
            optional($.type_parameters),
            optional(seq(":", $._inheritance_specifiers)),
            optional($.type_constraints),
            field("body", $.class_body)
          ),
          seq(
            optional("indirect"),
            field("declaration_kind", "enum"),
            field("name", alias($._nominal_type_name, $.type_identifier)),
            optional($.type_parameters),
            optional(seq(":", $._inheritance_specifiers)),
            optional($.type_constraints),
            field("body", $.enum_class_body)
          )
        )
      ),
    class_body: ($) => seq("{", optional($._class_member_declarations), "}"),
    _inheritance_specifiers: ($) =>
      prec.left(sep1($._annotated_inheritance_specifier, choice(",", "&"))),
    inheritance_specifier: ($) =>
      prec.left(
        choice(
          seq(
            alias("nonisolated", $.member_modifier),
            field("inherits_from", $.user_type)
          ),
          field(
            "inherits_from",
            choice(
              alias($._inheritance_user_type, $.user_type),
              $.function_type,
              $.suppressed_constraint
            )
          )
        )
      ),
    _annotated_inheritance_specifier: ($) =>
      seq(repeat($.attribute), $.inheritance_specifier),
    type_parameters: ($) =>
      seq(
        "<",
        sep1Opt($.type_parameter, ","),
        optional($.type_constraints),
        ">"
      ),
    type_parameter: ($) =>
      seq(
        optional($.type_parameter_modifiers),
        optional("let"),
        $._type_parameter_possibly_packed,
        optional(seq(":", $._type))
      ),
    _type_parameter_possibly_packed: ($) =>
      choice(alias($._type_name, $.type_identifier), $.type_parameter_pack),

    // No trailing comma: swiftc rejects `where A == B,`. Besides matching the compiler, this
    // keeps a newline after the comma from ending the constraint list early (the implicit
    // semicolon would otherwise terminate the member before the next constraint).
    type_constraints: ($) =>
      prec.right(seq($.where_keyword, sep1($.type_constraint, ","))),
    type_constraint: ($) =>
      choice($.inheritance_constraint, $.equality_constraint),
    inheritance_constraint: ($) =>
      seq(
        repeat($.attribute),
        field("constrained_type", $._constrained_type),
        ":",
        field("inherits_from", $._possibly_implicitly_unwrapped_type)
      ),
    equality_constraint: ($) =>
      seq(
        repeat($.attribute),
        field("constrained_type", $._constrained_type),
        $._eq_eq,
        field("must_equal", $._type)
      ),
    _constraint_identifier: ($) =>
      seq(
        alias($._type_name, $.simple_identifier),
        repeat(
          seq(
            $._dot,
            alias(choice($._nominal_type_name, "self"), $.simple_identifier)
          )
        )
      ),
    _constrained_type: ($) =>
      choice(
        alias($._constraint_identifier, $.identifier),
        seq(
          $._unannotated_type,
          optional(
            seq(
              ".",
              sep1(
                alias(choice($._nominal_type_name, "self"), $.simple_identifier),
                "."
              )
            )
          )
        )
      ),
    _member_directive: ($) =>
      choice($.directive, $.diagnostic, $._attributed_macro_invocation, $.macro_invocation),
    _class_member_separator: ($) => choice($._semi, $.multiline_comment),
    _class_member_declarations: ($) =>
      seq(
        sep1(
          choice($._type_level_declaration, $._member_directive),
          $._class_member_separator
        ),
        optional($._class_member_separator)
      ),
    _function_value_parameters: ($) =>
      repeat1(
        seq("(", optional(sep1Opt($._function_value_parameter, ",")), ")")
      ),
    _function_value_parameter: ($) =>
      seq(
        repeat($.attribute),
        $.parameter,
        optional(seq($._equal_sign, field("default_value", $._expression)))
      ),
    parameter: ($) =>
      seq(
        optional(field("external_name", $.simple_identifier)),
        field("name", $.simple_identifier),
        ":",
        optional($.parameter_modifiers),
        field("type", $._possibly_implicitly_unwrapped_type),
        optional($._three_dot_operator)
      ),
    _non_constructor_function_decl: ($) =>
      seq(
        "func",
        field("name", choice($.simple_identifier, $._referenceable_operator, $._range_operator))
      ),
    _referenceable_operator: ($) => operator_name($, $._assignment_and_operator),
    // Hide the fact that certain symbols come from the custom scanner by aliasing them to their
    // string variants. This keeps us from having to see them in the syntax tree (which would be
    // noisy) but allows callers to refer to them as nodes by their text form like with any
    // operator.
    _equal_sign: ($) => alias($._eq_custom, "="),
    _eq_eq: ($) => alias($._eq_eq_custom, "=="),
    _dot: ($) => alias($._dot_custom, "."),
    _arrow_operator: ($) => alias($._arrow_operator_custom, "->"),
    _conjunction_operator: ($) => alias($._conjunction_operator_custom, "&&"),
    _disjunction_operator: ($) => alias($._disjunction_operator_custom, "||"),
    _nil_coalescing_operator: ($) =>
      alias($._nil_coalescing_operator_custom, "??"),
    _double_optional: ($) => alias($._double_optional_custom, "??"),
    _as: ($) => alias($._as_custom, "as"),
    _as_quest: ($) => alias($._as_quest_custom, "as?"),
    _as_bang: ($) => alias($._as_bang_custom, "as!"),
    _hash_symbol: ($) => alias($._hash_symbol_custom, "#"),
    bang: ($) => choice($._bang_custom, "!"),
    _async_keyword: ($) => alias($._async_keyword_custom, "async"),
    _async_modifier: ($) => token("async"),
    throws: ($) => choice($._throws_keyword, $._rethrows_keyword),
    throws_clause: ($) =>
      seq($._throws_keyword, "(", field("type", $._unannotated_type), ")"),
    enum_class_body: ($) =>
      seq(
        "{",
        repeat(choice($.enum_entry, $._type_level_declaration, $._member_directive)),
        "}"
      ),
    enum_entry: ($) =>
      seq(
        optional($.modifiers),
        optional("indirect"),
        "case",
        sep1(
          seq(
            field("name", $.simple_identifier),
            optional($._enum_entry_suffix)
          ),
          ","
        ),
        optional(";")
      ),
    _enum_entry_suffix: ($) =>
      choice(
        field("data_contents", $.enum_type_parameters),
        seq($._equal_sign, field("raw_value", $._expression))
      ),
    enum_type_parameters: ($) =>
      seq(
        "(",
        optional(
          sep1(
            seq(
              optional(
                seq(
                  choice(
                    $.simple_identifier,
                    seq($.wildcard_pattern, optional($.simple_identifier))
                  ),
                  ":"
                )
              ),
              $._type,
              optional(seq($._equal_sign, $._expression))
            ),
            ","
          )
        ),
        ")"
      ),
    protocol_declaration: ($) =>
      seq(optional($.modifiers), $._protocol_header_and_body),
    _protocol_header_and_body: ($) =>
      prec.right(
        seq(
          field("declaration_kind", "protocol"),
          field("name", alias($._nominal_type_name, $.type_identifier)),
          optional($.type_parameters),
          optional(seq(":", $._protocol_inheritance_specifiers)),
          optional($.type_constraints),
          field("body", $.protocol_body)
        )
      ),
    _protocol_inheritance_specifiers: ($) =>
      choice(
        $._inheritance_specifiers,
        seq(
          alias($._class_constraint, $.inheritance_specifier),
          optional(seq(",", $._inheritance_specifiers))
        )
      ),
    _class_constraint: ($) =>
      field("inherits_from", alias($._class_constraint_type, $.user_type)),
    _class_constraint_type: ($) => alias("class", $.type_identifier),
    protocol_body: ($) =>
      seq("{", optional($._protocol_member_declarations), "}"),
    _protocol_member_declarations: ($) =>
      seq(
        sep1(choice($._protocol_member_declaration, $._member_directive), $._semi),
        optional($._semi)
      ),
    _protocol_member_declaration: ($) =>
      choice(
        alias(
          seq(
            $._bodyless_function_declaration,
            optional(field("body", $.function_body))
          ),
          $.protocol_function_declaration
        ),
        $.init_declaration,
        $.deinit_declaration,
        $.protocol_property_declaration,
        $.typealias_declaration,
        $.associatedtype_declaration,
        $.subscript_declaration
      ),
    init_declaration: ($) =>
      prec.right(
        seq(
          optional($.modifiers),
          optional("class"),
          field("name", "init"),
          optional(choice($._quest, $.bang)),
          optional($.type_parameters),
          $._function_value_parameters,
          optional($._async_keyword),
          optional(choice($.throws_clause, $.throws)),
          optional($.type_constraints),
          optional(field("body", $.function_body))
        )
      ),
    deinit_declaration: ($) =>
      prec.right(
        seq(optional($.modifiers), "deinit", field("body", $.function_body))
      ),
    subscript_declaration: ($) =>
      prec.right(
        seq(
          optional($.modifiers),
          "subscript",
          optional($.type_parameters),
          $._function_value_parameters,
          optional(
            seq(
              $._arrow_operator,
              optional($.parameter_modifiers),
              field("return_type", $._possibly_implicitly_unwrapped_type)
            )
          ),
          optional($.type_constraints),
          $.computed_property
        )
      ),
    computed_property: ($) =>
      seq(
        "{",
        choice(
          optional($.statements),
          repeat(
            choice($.computed_getter, $.computed_setter, $.computed_modify)
          )
        ),
        "}"
      ),
    // Ownership and legacy addressor specifiers fold into the existing computed rules so the
    // declared conflict set (computed_getter/computed_setter/computed_modify vs local
    // declarations) keeps covering accessor-vs-statement ambiguity without new entries.
    computed_getter: ($) =>
      seq(
        accessor_attributes($),
        choice($.getter_specifier, $.borrow_specifier, $.read_specifier),
        optional($._block)
      ),
    computed_modify: ($) =>
      seq(accessor_attributes($), $.modify_specifier, optional($._block)),
    computed_setter: ($) =>
      seq(
        accessor_attributes($),
        choice(
          $.setter_specifier,
          $.mutate_specifier,
          $.unsafe_address_specifier,
          $.unsafe_mutable_address_specifier
        ),
        optional(seq("(", $.simple_identifier, ")")),
        optional($._block)
      ),
    getter_specifier: ($) =>
      seq(optional(choice($.mutation_modifier, "borrowing", "consuming")), "get", optional($._getter_effects)),
    setter_specifier: ($) => seq(optional($.mutation_modifier), "set"),
    modify_specifier: ($) => seq(optional($.mutation_modifier), "_modify"),
    borrow_specifier: ($) => seq(optional($.mutation_modifier), "borrow"),
    read_specifier: ($) => seq(optional($.mutation_modifier), "_read"),
    mutate_specifier: ($) => seq(optional($.mutation_modifier), "mutate"),
    unsafe_address_specifier: ($) =>
      seq(optional($.mutation_modifier), "unsafeAddress"),
    unsafe_mutable_address_specifier: ($) =>
      seq(optional($.mutation_modifier), "unsafeMutableAddress"),
    _getter_effects: ($) =>
      repeat1(choice($._async_keyword, $.throws_clause, $.throws)),
    operator_declaration: ($) =>
      seq(
        choice(
          seq(
            choice("prefix", "infix", "postfix"),
            "operator",
            $._referenceable_operator
          ),
          seq(choice("prefix", "infix", "postfix"), "operator", $._range_operator)
        ),
        optional(seq(":", $.simple_identifier)),
        optional($.deprecated_operator_declaration_body)
      ),
    // The Swift compiler no longer accepts these, but some very old code still uses it.
    deprecated_operator_declaration_body: ($) =>
      seq("{", repeat(choice($.simple_identifier, $._basic_literal)), "}"),
    precedence_group_declaration: ($) =>
      seq(
        "precedencegroup",
        $.simple_identifier,
        "{",
        optional($.precedence_group_attributes),
        "}"
      ),
    precedence_group_attributes: ($) => repeat1($.precedence_group_attribute),
    precedence_group_attribute: ($) =>
      seq(
        $.simple_identifier,
        ":",
        choice($.simple_identifier, $.boolean_literal)
      ),
    associatedtype_declaration: ($) =>
      seq(
        optional($.modifiers),
        "associatedtype",
        field("name", alias($._type_name, $.type_identifier)),
        // `associatedtype Index: Equatable, Comparable, Hashable`
        optional(seq(":", sep1(field("must_inherit", $._type), ","))),
        optional(seq($._equal_sign, field("default_value", $._type))),
        optional($.type_constraints)
      ),
    ////////////////////////////////
    // Attributes - https://docs.swift.org/swift-book/ReferenceManual/Attributes.html
    ////////////////////////////////
    attribute: ($) =>
      seq(
        "@",
        choice(
          alias($._rethrows_attribute_name, $.user_type),
          seq(
            alias($._abi_attribute_name, $.user_type),
            "(",
            $.abi_function_signature,
            ")"
          ),
          seq(
            alias($._effects_attribute_name, $.user_type),
            "(",
            sep1Opt(
              choice(
                seq("notEscaping", field("source", $.effect_path)),
                seq(
                  "escaping",
                  field("source", $.effect_path),
                  choice("=>", $._arrow_operator),
                  field("destination", $.effect_path)
                ),
                $._attribute_argument
              ),
              ","
            ),
            ")"
          ),
          seq(
            alias($._specialize_attribute_name, $.user_type),
            "(",
            repeat(seq(choice($._attribute_argument, $._specialize_target), ",")),
            optional(
              seq(
                alias("availability", $.simple_identifier),
                ":",
                sep1($._availability_argument, ","),
                ";"
              )
            ),
            optional(seq($._specialize_target, ",")),
            $.type_constraints,
            ")"
          ),
          seq(alias($._specialized_attribute_name, $.user_type), "(", $.type_constraints, ")"),
          seq(
            $.user_type,
            optional(seq("(", optional(sep1Opt($._attribute_argument, ",")), ")"))
          )
        )
      ),
    _rethrows_attribute_name: ($) => alias($._rethrows_keyword, $.type_identifier),
    _abi_attribute_name: ($) => alias("abi", $.type_identifier),
    _effects_attribute_name: ($) => alias("_effects", $.type_identifier),
    effect_path: ($) =>
      seq(
        field("root", choice($.simple_identifier, $.self_expression)),
        repeat(
          seq(
            ".",
            choice(
              $.integer_literal,
              "*",
              "**",
              seq($.simple_identifier, optional(token.immediate("**")))
            )
          )
        )
      ),
    _specialize_target: ($) =>
      seq(
        alias("target", $.simple_identifier),
        ":",
        $.identifier,
        optional(choice(seq("(", ")"), $._unapplied_function_labels))
      ),
    _specialize_attribute_name: ($) => alias("_specialize", $.type_identifier),
    _specialized_attribute_name: ($) => alias("specialized", $.type_identifier),
    _extern_attribute: ($) =>
      seq(
        "@",
        alias($._extern_attribute_name, $.user_type),
        "(",
        alias("c", $.simple_identifier),
        optional(seq(",", $._string_literal)),
        ")"
      ),
    _silgen_attribute: ($) =>
      seq(
        "@",
        alias($._silgen_attribute_name, $.user_type),
        "(",
        optional(seq(alias("raw", $.simple_identifier), ":")),
        $._string_literal,
        ")"
      ),
    _extern_attribute_name: ($) => alias("_extern", $.type_identifier),
    _silgen_attribute_name: ($) => alias("_silgen_name", $.type_identifier),
    _nsmanaged_attribute: ($) => seq("@", alias($._nsmanaged_attribute_name, $.user_type)),
    _nsmanaged_attribute_name: ($) => alias("NSManaged", $.type_identifier),
    _attribute_argument: ($) =>
      choice(
        // labeled function parameters, used in custom property wrappers
        seq($.simple_identifier, ":", $._expression),
        // Unlabeled function parameters, simple identifiers, or `*`
        $._expression,
        // References to param names (used in `@objc(foo:bar:)`)
        repeat1(seq($.simple_identifier, ":")),
        // Version restrictions (iOS 3.4.5, Swift 5.0.0)
        seq(repeat1($.simple_identifier), sep1($.integer_literal, ".")),
        // Labeled version restrictions (`@backDeployed(before: macOS 14)`)
        seq(
          $.simple_identifier,
          ":",
          repeat1($.simple_identifier),
          sep1($.integer_literal, ".")
        ),
        // Ownership pairs (`@_lifetime(borrow self)`). The first word is pinned to
        // `borrow`, a plain identifier with no operator or contextual-keyword role, so
        // this branch creates no conflicts. (`copy X` keeps parsing through the
        // `consume`-operator expression branch, as upstream.) Pinning `copy` as well was
        // tried: it is genuinely ambiguous with the consume operator and was reverted.
        // The second word may be `self`, which lexes as a keyword, not an identifier.
        seq("borrow", choice($.simple_identifier, $.self_expression)),
        // `self`-labeled arguments (`@_lifetime(self: copy self)`). `self` never lexes as
        // a simple identifier, so this does not overlap the labeled branch above.
        seq($.self_expression, ":", $._expression),
        // Labeled ownership pairs (`@_lifetime(dependent: borrow source)`). The value's
        // first word is pinned to `borrow`: `copy`-first values (`target: copy target`)
        // already parse through the plain labeled branch (the value is a `consume`
        // expression), and pinning `copy` here too is genuinely ambiguous with it.
        seq(
          $.simple_identifier,
          ":",
          "borrow",
          choice($.simple_identifier, $.self_expression)
        )
      ),
    ////////////////////////////////
    // Patterns - https://docs.swift.org/swift-book/ReferenceManual/Patterns.html
    ////////////////////////////////
    _universally_allowed_pattern: ($) =>
      choice(
        $.wildcard_pattern,
        $._tuple_pattern,
        $._type_casting_pattern,
        $._case_pattern
      ),
    _bound_identifier: ($) => field("bound_identifier", $.simple_identifier),

    _binding_pattern_no_expr: ($) =>
      seq(
        choice(
          $._universally_allowed_pattern,
          $._binding_pattern,
          $._bound_identifier
        ),
        optional($._quest)
      ),
    _no_expr_pattern_already_bound: ($) =>
      seq(
        choice($._universally_allowed_pattern, $._bound_identifier),
        optional($._quest)
      ),
    _binding_pattern_with_expr: ($) =>
      seq(
        choice(
          $._universally_allowed_pattern,
          $._binding_pattern,
          alias($._closed_range_pattern, $.range_expression),
          alias($._open_end_range_pattern, $.open_end_range_expression),
          $._expression
        ),
        optional($._quest)
      ),
    _non_binding_pattern_with_expr: ($) =>
      seq(
        choice($._universally_allowed_pattern, $._expression),
        optional($._quest)
      ),
    value_binding_pattern: ($) => field("mutability", choice("var", "let")),
    _possibly_async_binding_pattern_kind: ($) =>
      seq(optional($._async_modifier), $.value_binding_pattern),
    _binding_kind_and_pattern: ($) =>
      seq(
        $._possibly_async_binding_pattern_kind,
        $._no_expr_pattern_already_bound
      ),
    wildcard_pattern: ($) => "_",
    _tuple_pattern_item: ($) =>
      choice(
        seq(
          $.simple_identifier,
          seq(":", alias($._binding_pattern_with_expr, $.pattern))
        ),
        alias($._binding_pattern_with_expr, $.pattern)
      ),
    _tuple_pattern: ($) => seq("(", sep1Opt($._tuple_pattern_item, ","), ")"),
    _case_pattern: ($) =>
      seq(
        optional("case"),
        optional($.user_type), // XXX this should just be _type but that creates ambiguity
        $._dot,
        choice($.simple_identifier, alias("self", $.simple_identifier)),
        repeat(seq($._dot, field("suffix", choice($.simple_identifier, alias("self", $.simple_identifier))))),
        optional(choice($._tuple_pattern, $._unapplied_function_labels, seq("(", ")")))
      ),
    _unapplied_function_labels: ($) =>
      seq("(", repeat1(seq(field("label", choice($.simple_identifier, $.wildcard_pattern)), ":")), ")"),
    _range_bound_value: ($) =>
      choice(
        $._expression,
        alias($._parenthesized_range_bound, $.tuple_expression),
        alias($._range_bound_sum, $.additive_expression),
        alias($._range_bound_product, $.multiplicative_expression)
      ),
    _range_bound_product: ($) =>
      prec.left(
        PRECS.multiplication,
        seq(
          field("lhs", alias($._parenthesized_range_bound, $.tuple_expression)),
          field("op", $._multiplicative_operator),
          field("rhs", $._expression)
        )
      ),
    _range_bound_sum: ($) =>
      prec.left(
        PRECS.addition,
        seq(
          field("lhs", alias($._parenthesized_range_bound, $.tuple_expression)),
          field("op", $._additive_operator),
          field("rhs", $._expression)
        )
      ),
    _parenthesized_range_bound: ($) =>
      seq("(", field("value", $._range_bound_value), ")"),
    _range_pattern_start: ($) =>
      choice(
        alias($._implicit_member_bound, $.prefix_expression),
        alias($._parenthesized_range_bound, $.tuple_expression)
      ),
    _closed_range_pattern: ($) =>
      prec.right(
        PRECS.range,
        seq(
          field("start", $._range_pattern_start),
          field("op", $._range_operator),
          field("end", $._expr_hack_at_ternary_binary_suffix)
        )
      ),
    _open_end_range_pattern: ($) =>
      prec.right(
        PRECS.range,
        seq(
          field("start", $._range_pattern_start),
          $._three_dot_operator
        )
      ),
    _implicit_member_bound: ($) =>
      seq(field("operation", $._dot), field("target", $.simple_identifier)),
    _type_casting_pattern: ($) =>
      choice(
        seq("is", $._type),
        seq(alias($._binding_pattern_no_expr, $.pattern), $._as, $._type)
      ),
    _binding_pattern: ($) =>
      choice(
        seq(
          seq(optional("case"), $.value_binding_pattern),
          $._no_expr_pattern_already_bound
        ),
        seq("case", $._tuple_pattern)
      ),

    // ==========
    // Modifiers
    // ==========
    // A conditional-compilation directive may interrupt a modifier run, and modifiers may
    // follow it (`@a #if X @b func f`, `#if !DEBUG @exclusivity(unchecked) #endif ... var x`).
    // The first element is pinned to a real modifier so a lone directive never parses as
    // modifiers: `#if X` on its own stays a directive statement with unchanged trees.
    // Keep both parses of a following `class` until the next token distinguishes
    // a nested type from a modified member such as `public override class var`.
    modifiers: ($) =>
      choice(
        declaration_modifiers($),
        declaration_modifiers($, $._silgen_attribute)
      ),
    _optional_body_modifiers: ($) =>
      declaration_modifiers($, choice($._extern_attribute, $._silgen_attribute, $._nsmanaged_attribute)),
    _locally_permitted_modifiers: ($) =>
      repeat1(choice($.attribute, $._locally_permitted_modifier)),
    parameter_modifiers: ($) => repeat1($.parameter_modifier),
    _modifier: ($) =>
      choice($._non_local_scope_modifier, $._locally_permitted_modifier),
    _non_local_scope_modifier: ($) =>
      choice(
        $.member_modifier,
        $.visibility_modifier,
        $.function_modifier,
        $.mutation_modifier,
        $.property_modifier,
        $.parameter_modifier
      ),
    // NOTE: this must be a named rule, not an inline `alias(seq(...))`: an inline aliased
    // seq distributes the alias over its tokens, yielding one `member_modifier` per token
    // (`nonisolated`, `(`, `unsafe`, `)`) instead of one node. Aliasing the named rule
    // reference keeps the match whole.
    _nonisolated_modifier: ($) =>
      choice(
        seq("nonisolated", optional(seq("(", "unsafe", ")"))),
        $._nonsending_modifier
      ),
    _nonsending_modifier: ($) => seq("nonisolated", "(", "nonsending", ")"),
    _local_modifier: ($) => "_local",
    _locally_permitted_modifier: ($) =>
      choice(
        $.ownership_modifier,
        $.inheritance_modifier,
        $.property_behavior_modifier,
        // `nonisolated(unsafe) var x` is legal inside function bodies too. Aliased to
        // member_modifier so local and top-level trees use the same node kind.
        alias($._nonisolated_modifier, $.member_modifier)
      ),
    property_behavior_modifier: ($) => "lazy",
    type_modifiers: ($) =>
      repeat1(
        choice($.attribute, alias($._nonsending_modifier, $.member_modifier))
      ),
    // `nonisolated` lives in `_locally_permitted_modifier` (aliased here) rather than here:
    // defining it in both places makes the `modifiers` repeat match it twice, yielding
    // duplicate `member_modifier` siblings for one keyword. The alias keeps the node kind
    // the corpus and queries expect.
    member_modifier: ($) => choice("override", "convenience", "required"),
    visibility_modifier: ($) =>
      seq(
        choice(
          "public",
          "private",
          "internal",
          "fileprivate",
          "open",
          "package"
        ),
        optional(seq("(", "set", ")"))
      ),
    type_parameter_modifiers: ($) => repeat1($.attribute),
    function_modifier: ($) => choice("infix", "postfix", "prefix"),
    mutation_modifier: ($) => choice("mutating", "nonmutating"),
    property_modifier: ($) =>
      choice("static", "dynamic", "optional", "class", "distributed"),
    inheritance_modifier: ($) => choice("final"),
    parameter_modifier: ($) =>
      choice(
        "inout",
        "@escaping",
        "@autoclosure",
        "sending",
        $._parameter_ownership_modifier
      ),
    ownership_modifier: ($) =>
      choice("weak", "unowned", "unowned(safe)", "unowned(unsafe)"),
    // `__consuming`, `__owned` and `__shared` are the legacy (double-underscore) spellings of
    // the ownership modifiers, still used across swift-collections and NIO.
    _parameter_ownership_modifier: ($) =>
      choice(
        "borrowing",
        "consuming",
        "isolated",
        "__consuming",
        "__owned",
        "__shared"
      ),
    use_site_target: ($) =>
      seq(
        choice(
          "property",
          "get",
          "set",
          "receiver",
          "param",
          "setparam",
          "delegate"
        ),
        ":"
      ),
    directive: ($) =>
      prec.right(
        PRECS.comment,
        choice(
          seq(alias($._directive_if, "#if"), $._compilation_condition),
          seq(alias($._directive_elseif, "#elseif"), $._compilation_condition),
          seq(alias($._directive_else, "#else")),
          seq(alias($._directive_endif, "#endif"))
        )
      ),
    _compilation_condition: ($) =>
      prec.right(
        choice(
          seq("os", "(", $.simple_identifier, ")"),
          seq("arch", "(", $.simple_identifier, ")"),
          seq(
            "swift",
            "(",
            $._comparison_operator,
            sep1($.integer_literal, "."),
            ")"
          ),
          seq(
            "compiler",
            "(",
            $._comparison_operator,
            sep1($.integer_literal, "."),
            ")"
          ),
          seq(
            "canImport",
            "(",
            sep1($.simple_identifier, "."),
            optional(
              seq(
                ",",
                choice("_version", "_underlyingVersion"),
                ":",
                sep1($.integer_literal, ".")
              )
            ),
            ")"
          ),
          seq("targetEnvironment", "(", $.simple_identifier, ")"),
          // Builtin configurations with a single identifier argument:
          // `_runtime(_multithreaded)`, `objectFormat(MachO)`,
          // `hasFeature(Embedded)`, and `_pointerBitWidth(_64)`.
          seq("_runtime", "(", $.simple_identifier, ")"),
          seq("objectFormat", "(", $.simple_identifier, ")"),
          seq("hasFeature", "(", $.simple_identifier, ")"),
          seq("_pointerBitWidth", "(", $.simple_identifier, ")"),
          seq("_hasAtomicBitWidth", "(", $.simple_identifier, ")"),
          seq("_ptrauth", "(", $.simple_identifier, ")"),
          seq("_endian", "(", $.simple_identifier, ")"),
          $.boolean_literal,
          $.simple_identifier,
          seq("(", $._compilation_condition, ")"),
          seq("!", $._compilation_condition),
          seq(
            $._compilation_condition,
            $._conjunction_operator,
            $._compilation_condition
          ),
          seq(
            $._compilation_condition,
            $._disjunction_operator,
            $._compilation_condition
          )
        )
      ),
    _diagnostic_message: ($) =>
      choice(
        seq('"', repeat($._line_string_content), '"'),
        seq('"""', repeat($._multi_line_string_content), '"""'),
        $.raw_str_end_part
      ),
    diagnostic: ($) =>
      prec(
        PRECS.comment,
        seq(
          $._hash_symbol,
          choice(
            // Using regexes here, rather than actually validating the string literal, because complex string literals
            // cannot be used inside `token()` and we need that to ensure we get the right precedence.
            seq(token(seq(choice("error", "warning"), /[ \t]*\([ \t]*\r?\n/)), $._diagnostic_message, ")"),
            seq(/error([^\r\n]*)/),
            seq(/warning([^\r\n]*)/),
            seq(/sourceLocation([^\r\n]*)/)
          )
        )
      ),
    // Dumping ground for any nodes that used to exist in the grammar, but have since been removed for whatever
    // reason.
    // Neovim applies updates non-atomically to the parser and the queries. Meanwhile, `tree-sitter` rejects any query
    // that contains any unrecognized nodes. Putting those two facts together, we see that we must never remove nodes
    // that once existed.
    unused_for_backward_compatibility: ($) =>
      choice(alias("unused1", "try?"), alias("unused2", "try!")),
  },
});
function accessor_attributes($) {
  return repeat(choice($.attribute, alias($._silgen_attribute, $.attribute)));
}

function attributed_macro_conflicts($) {
  const macro = $._attributed_macro_invocation;
  const locals = [
    $._local_property_declaration,
    $._local_typealias_declaration,
    $._local_function_declaration,
    $._local_class_declaration,
    $._local_protocol_declaration,
  ];
  const inClosure = [macro, $._lambda_type_declaration, ...locals];
  const inProperty = [macro, ...locals, $.computed_getter, $.computed_modify, $.computed_setter];
  return [
    [macro, $.modifiers],
    [macro, $.modifiers, $._optional_body_modifiers],
    [macro, ...locals],
    inClosure,
    [...inClosure, $.modifiers],
    inProperty,
    [...inProperty, $.modifiers],
  ];
}

function declaration_modifiers($, requiredAttribute) {
  const modifier = choice(
    $._non_local_scope_modifier,
    $.attribute,
    $._locally_permitted_modifier
  );
  const tail = repeat(choice($.directive, modifier));
  const modifiers = seq(modifier, tail);
  return requiredAttribute
    ? seq(optional(modifiers), alias(requiredAttribute, $.attribute), tail)
    : modifiers;
}

function simple_identifier(name) {
  return choice(prec(PRECS.expr, name), "each", "repeat", new RegExp(RESERVED_WORDS.join("|")));
}

function expression($, primary, operand) {
  return prec(
    PRECS.expr,
    choice(
      $.simple_identifier,
      $._unary_expression,
      $._binary_expression,
      $.ternary_expression,
      primary,
      $.if_statement,
      $.switch_statement,
      $.assignment,
      $.value_parameter_pack,
      $.value_pack_expansion,
      seq(operand, alias($._immediate_quest, "?"))
    )
  );
}

function primary_expression($, ...operators) {
  return choice(
    $.tuple_expression,
    $._basic_literal,
    $.lambda_literal,
    $.special_literal,
    $.playground_literal,
    $.array_literal,
    $.dictionary_literal,
    $.self_expression,
    $.super_expression,
    $.try_expression,
    $.await_expression,
    $.consume_expression,
    $.unsafe_expression,
    $.discard_statement,
    ...operators,
    $.key_path_expression,
    $.key_path_string_expression,
    prec.right(
      PRECS.fully_open_range,
      alias($._three_dot_operator, $.fully_open_range)
    )
  );
}

function named_identifier($) {
  return choice(
    TYPE_NAME,
    /`[^\r\n`]+`/,
    token(seq("$", /[0-9]*/, LEXICAL_IDENTIFIER)),
    $._contextual_simple_identifier
  );
}

function contextual_identifiers($) {
  return ["actor", "async", "consume", "copy", "discard", "lazy", "final", "weak", "package", "prefix", "unsafe", "_local", $._parameter_ownership_modifier];
}

function abi_parameters($) {
  return seq(
    "(",
    optional(sep1Opt(seq(optional($.attribute), $.parameter), ",")),
    ")"
  );
}

function function_signature($, parameters) {
  return prec.right(
    seq(
      $._non_constructor_function_decl,
      optional($.type_parameters),
      parameters,
      optional($._async_keyword),
      optional(choice($.throws_clause, $.throws)),
      optional(
        seq(
          $._arrow_operator,
          optional($.parameter_modifiers),
          field("return_type", $._possibly_implicitly_unwrapped_type)
        )
      ),
      optional($.type_constraints)
    )
  );
}

function operator_name($, assignment) {
  return choice(
    $.custom_operator,
    $._comparison_operator,
    $._additive_operator,
    $._multiplicative_operator,
    $._equality_operator,
    assignment,
    "++",
    "--",
    $.bang,
    "~",
    "|",
    "^",
    "<<",
    ">>",
    "&"
  );
}

function type_choices($, user_type) {
  return choice(
    user_type,
    $.tuple_type,
    $.function_type,
    $.array_type,
    $.dictionary_type,
    $.optional_type,
    $.metatype,
    $.bracket_qualified_type,
    $.opaque_type,
    $.existential_type,
    $.protocol_composition_type,
    $.type_parameter_pack,
    $.type_pack_expansion,
    $.suppressed_constraint
  );
}

function named_type_operand($) {
  return choice($._unannotated_type, alias($._each_user_type, $.user_type));
}

function quantified_type_operand($) {
  return choice(
    named_type_operand($),
    alias($._each_composition, $.protocol_composition_type)
  );
}

function sep1(rule, separator) {
  return seq(rule, repeat(seq(separator, rule)));
}
function sep1Opt(rule, separator) {
  return seq(rule, repeat(seq(separator, rule)), optional(separator));
}

function tree_sitter_version_supports_emoji() {
  try {
    return (
      TREE_SITTER_CLI_VERSION_MAJOR > 0 ||
      TREE_SITTER_CLI_VERSION_MINOR > 20 ||
      TREE_SITTER_CLI_VERSION_PATCH >= 5
    );
  } catch (err) {
    if (err instanceof ReferenceError) {
      return false;
    } else {
      throw err;
    }
  }
}
