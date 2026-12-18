// sloplint: extend the vendored tree-sitter-javascript grammar (vendor/tree-sitter-javascript)
// instead of the npm package `tree-sitter-javascript/grammar`. The grammar
// modules are ES modules. tree-sitter-cli 0.27.1 loads them with Node v26.12.0 and
// with `--js-runtime native` (no Node); both give byte-identical parser.c files.
import JavaScript from '../../tree-sitter-javascript/grammar.js';

const typeModuleKeywords = [
  'abstract', 'any', 'as', 'bigint', 'boolean', 'function', 'never', 'number', 'object',
  'satisfies', 'string', 'symbol', 'type', 'undefined', 'unknown',
];
const typedNameKeywords = ['as', 'satisfies', 'abstract', 'type'];
const typeAliasNameKeywords = typedNameKeywords.filter(keyword => keyword !== 'as');

function tupleLabel($) {
  return choice(reserved('type_name', $.identifier), alias(choice(
    ...typeModuleKeywords, 'false', 'import', 'infer', 'keyof', 'new', 'null',
    'readonly', 'this', 'true', 'typeof', 'unique', 'void',
  ), $.identifier));
}

function predicateName($, identifier) {
  return choice(
    identifier,
    alias(choice(
      ...typeModuleKeywords.filter(keyword => keyword !== 'function'),
      'accessor', 'asserts', 'declare', 'infer', 'keyof', 'module',
      'namespace', 'override', 'private', 'protected', 'public', 'readonly',
      'unique',
    ), $.identifier),
    $.this,
  );
}

function classDeclaration($, body) {
  return prec.left('declaration', seq(
    repeat(field('decorator', $.decorator)),
    'class',
    field('name', $._type_identifier),
    field('type_parameters', optional(alias($._declaration_type_parameters, $.type_parameters))),
    optional($.class_heritage),
    field('body', body),
    optional($._automatic_semicolon),
  ));
}

function typeAliasDeclaration($, name) {
  return seq(
    'type',
    field('name', name),
    field('type_parameters', optional(alias($._declaration_type_parameters, $.type_parameters))),
    '=',
    field('value', $.type),
    $._semicolon,
  );
}

function conditionalType($, left) {
  return prec.right(seq(
    field('left', left),
    'extends',
    field('right', $.type),
    '?',
    field('consequence', $.type),
    ':',
    field('alternative', $.type),
  ));
}

function propertySignatureName($) {
  return seq(
    optional($.accessibility_modifier),
    optional('static'),
    optional($.override_modifier),
    optional('readonly'),
    field('name', $._property_name),
    optional('?'),
  );
}

function assertedAssignmentList(ordinary, asserted, rest, tail = rest) {
  return seq(
    optional(seq(commaSep1(ordinary), ',')),
    choice(
      rest,
      seq(
        asserted,
        repeat(seq(',', choice(ordinary, asserted))),
        optional(seq(',', tail)),
      ),
    ),
  );
}

export default function defineGrammar(dialect) {
  return grammar(JavaScript, {
    name: dialect,

    reserved: {
      type_name: _ => [...JavaScript.grammar.reserved.global, 'enum'],
      type_alias_name: _ => [...JavaScript.grammar.reserved.global, 'as'],
      asserted_predicate_name: _ => [...JavaScript.grammar.reserved.global, 'enum', 'is'],
      type_query: _ => JavaScript.grammar.reserved.global.filter(word => word.value !== 'super'),
    },

    externals: ($, previous) => previous.concat([
      $._function_signature_automatic_semicolon,
      $._type_member_automatic_semicolon,
      $.__error_recovery,
    ]),

    supertypes: ($, previous) => previous.concat([
      $.type,
      $.primary_type,
    ]),

    precedences: ($, previous) => previous.concat([
      [
        'call',
        'instantiation',
        'unary',
        'binary',
        $.await_expression,
        $.arrow_function,
      ],
      [
        'extends',
        'instantiation',
      ],
      [
        $._grouped_query_intersection,
        $.intersection_type,
        $._grouped_query_union,
        $.union_type,
        $.conditional_type,
        $._grouped_query_conditional,
        $.function_type,
        'binary',
        $.type_predicate,
        $.readonly_type,
      ],
      [$.mapped_type_clause, $.primary_expression],
      [$.accessibility_modifier, $.primary_expression],
      ['unary_void', $.expression],
      [$.extends_clause, $.primary_expression],
      ['unary', 'assign'],
      ['declaration', $.expression],
      [$.predefined_type, $.unary_expression],
      [$.type, $.flow_maybe_type],
      [$.tuple_type, $.array_type, $.pattern, $.type],
      [$.readonly_type, $.pattern],
      [$.readonly_type, $.primary_expression],
      [$.type_query, $.subscript_expression, $.expression],
      [$.type_query, $._type_query_subscript_expression],
      [$.nested_type_identifier, $.generic_type, $.primary_type, $.lookup_type, $.index_type_query, $.type],
      [$.as_expression, $.satisfies_expression, $.primary_type],
      [$._type_query_member_expression, $.member_expression],
      [$.member_expression, $._type_query_member_expression_in_type_annotation],
      [$._type_query_member_expression, $.primary_expression],
      [$._type_query_subscript_expression, $.subscript_expression],
      [$._type_query_subscript_expression, $.primary_expression],
      [$._type_query_call_expression, $.primary_expression],
      [$._type_query_instantiation_expression, $.primary_expression],
      [$.type_query, $.primary_expression],
      [$.type_query, $.unary_expression],
      [$.override_modifier, $.primary_expression],
      [$.decorator_call_expression, $.decorator],
      [$.call_expression, $._type_query_call_expression],
      [$.call_expression, $._type_query_call_expression_in_type_annotation],
      [$.new_expression, $.primary_expression],
      [$.meta_property, $.primary_expression],
      [$.construct_signature, $._property_name],
    ]),

    conflicts: ($, previous) => previous.concat([
    [$.primary_expression, $._type_alias_declaration_as],
      [$.conditional_type, $._asserted_type_predicate],
      [$._asserted_type_predicate, $.union_type],
      [$._asserted_type_predicate, $.intersection_type],
      [$.primary_expression, $.module],
      [$.primary_expression, $.internal_module],
      [$.primary_expression, $.type_alias_declaration],
      [$.undefined, $._type_module_name],
      [$.true, $.optional_tuple_parameter],
      [$.false, $.optional_tuple_parameter],
      [$.null, $.optional_tuple_parameter],
      [$.undefined, $.optional_tuple_parameter],
      [$.this, $.optional_tuple_parameter],
      [$._nested_type_module, $.nested_type_identifier],
      [$.primary_expression, $._type_module_name],
      [$.predefined_type, $._type_module_name],
      [$._type_module_name, $.primary_type],
      [$.optional_tuple_parameter, $.predefined_type],
      [$.literal_type, $.pattern],
      [$.primary_expression, $.pattern, $.literal_type],
      [$.predefined_type, $.pattern],
      [$.primary_expression, $.pattern, $.predefined_type],
      [$.call_expression, $.instantiation_expression, $.binary_expression],
      [$.call_expression, $.instantiation_expression, $.binary_expression, $.unary_expression],
      [$.call_expression, $._type_query_import_call_expression],
      [$.call_expression, $._type_query_import_call_expression_in_type_annotation],
      [$.primary_expression, $._qualified_super_name],
      [$.call_expression, $.instantiation_expression, $.binary_expression, $.update_expression],
      [$.call_expression, $.instantiation_expression, $.binary_expression, $.await_expression],

      // This appears to be necessary to parse a parenthesized class expression
      [$.class],


      [$._call_signature, $.function_type],
      [$._call_signature, $.constructor_type],

      [$.primary_expression, $._asserted_assignment_target],
      [$.assignment_expression, $._asserted_assignment_lhs],
      [$.assignment_expression, $._ordinary_assignment_default],
      [$.assignment_expression, $.pattern, $._ordinary_assignment_default],
      [$.pattern, $._asserted_array_assignment_pattern],
      [$.primary_expression, $.pattern, $._asserted_array_assignment_pattern],
      [$.primary_expression, $.pattern, $._asserted_array_assignment_pattern, $.primary_type],
      [$.primary_expression, $.pattern, $._asserted_array_assignment_pattern, $.literal_type],
      [$.primary_expression, $.pattern, $._asserted_array_assignment_pattern, $.predefined_type],
      [$.primary_expression, $._parameter_name],
      [$.primary_expression, $._parameter_name, $.primary_type],
      [$.primary_expression, $.literal_type],
      [$.primary_expression, $.literal_type, $.rest_pattern],
      [$.primary_expression, $.predefined_type, $.rest_pattern],
      [$.primary_expression, $.primary_type],
      [$.primary_expression, $.generic_type],
      [$.primary_expression, $.predefined_type],
      [$.primary_expression, $.pattern, $.primary_type],
      [$._parameter_name, $.primary_type],
      [$.pattern, $.primary_type],

      [$.optional_tuple_parameter, $.primary_type],
      [$.rest_pattern, $.primary_type, $.primary_expression],

      [$.object, $.object_type],
      [$.object, $.object_pattern, $.object_type],
      [$.object, $.object_pattern, $._property_name],
      [$.object, $.object_pattern, $._asserted_object_assignment_pattern],
      [$.object, $.object_pattern, $._asserted_object_assignment_pattern, $._property_name],
      [$.object_pattern, $._asserted_object_assignment_pattern],
      [$.object_pattern, $.object_type],

      [$.array, $.tuple_type],
      [$.array, $.array_pattern, $.tuple_type],
      [$.array, $.array_pattern, $._asserted_array_assignment_pattern],
      [$.array_pattern, $.tuple_type],

      [$.template_literal_type, $.template_string],
    ]).concat(
      dialect === 'typescript' ? [
        [$.primary_type, $.type_parameter],
      ] : [
        [$.jsx_opening_element, $.type_parameter],
        [$.jsx_namespace_name, $.primary_type],
      ],
    ),

    inline: ($, previous) => previous
      .filter((rule) => ![
        '_formal_parameter',
        '_call_signature',
      ].includes(rule.name))
      .concat([
        $._type_identifier,
        $._jsx_start_opening_element,
      ]),

    rules: {
      public_field_definition: $ => seq(
        repeat(field('decorator', $.decorator)),
        optional(choice(
          seq('declare', optional($.accessibility_modifier)),
          seq($.accessibility_modifier, optional('declare')),
        )),
        choice(
          seq(optional(choice('static', 'abstract')), optional($.override_modifier), optional('readonly')),
          seq('readonly', 'abstract'),
        ),
        optional('accessor'),
        field('name', $._property_name),
        optional(choice('?', '!')),
        field('type', optional($.type_annotation)),
        optional($._initializer),
      ),

      // override original catch_clause, add optional type annotation
      catch_clause: $ => seq(
        'catch',
        optional(
          seq(
            '(',
            field(
              'parameter',
              choice($.identifier, $._destructuring_pattern),
            ),
            optional(
              // only types that resolve to 'any' or 'unknown' are supported
              // by the language but it's simpler to accept any type here.
              field('type', $.type_annotation),
            ),
            ')',
          ),
        ),
        field('body', $.statement_block),
      ),

      _deferred_import: $ => seq(
        field('object', alias('import', $.import)),
        '.',
        field('property', alias('defer', $.property_identifier)),
      ),

      _deferred_arguments: $ => seq(
        '(', $.expression, optional(seq(',', optional(seq($.expression, optional(','))))), ')',
      ),

      call_expression: $ => choice(
        prec('call', seq(
          field('function', alias($._deferred_import, $.member_expression)),
          field('arguments', alias($._deferred_arguments, $.arguments)),
        )),
        prec('call', seq(
          field('function', choice($.expression, $.import)),
          field('type_arguments', optional($.type_arguments)),
          field('arguments', $.arguments),
        )),
        prec('template_call', seq(
          field('function', choice($.primary_expression, $.new_expression, $.instantiation_expression)),
          field('arguments', $.template_string),
        )),
        // sloplint: every '?.' in this grammar goes through the JS `optional_chain`
        // terminal, aliased to the anonymous '?.' node the published grammar produces.
        // A literal '?.' anywhere makes tree-sitter keep `optional_chain` as a
        // non-terminal; the state after '?.' then loses the "properties" reserved word
        // set and `a?.delete(b)` and `a?.class` fail to parse.
        prec('member', seq(
          field('function', $.primary_expression),
          alias($.optional_chain, '?.'),
          field('type_arguments', optional($.type_arguments)),
          field('arguments', $.arguments),
        )),
      ),

      new_expression: $ => prec.right('new', seq(
        'new',
        field('constructor', $.primary_expression),
        field('type_arguments', optional($.type_arguments)),
        field('arguments', optional($.arguments)),
      )),

      assignment_expression: $ => prec.right('assign', seq(
        field('left', choice(
          $.parenthesized_expression,
          $._lhs_expression,
          $._asserted_destructuring_pattern,
        )),
        '=',
        field('right', $.expression),
      )),

      _for_header: ($, previous) => choice(
        previous,
        seq(
          '(',
          field('left', $._asserted_assignment_lhs),
          field('operator', choice('in', 'of')),
          field('right', $._expressions),
          ')',
        ),
      ),

      _asserted_destructuring_pattern: $ => choice(
        alias($._asserted_array_assignment_pattern, $.array_pattern),
        alias($._asserted_object_assignment_pattern, $.object_pattern),
      ),

      _asserted_array_assignment_pattern: $ => {
        const ordinary = optional(choice(
          prec.dynamic(-1, $._lhs_expression),
          alias($._ordinary_assignment_default, $.assignment_pattern),
        ));
        const assertedRest = alias($._asserted_rest_pattern, $.rest_pattern);
        return seq(
          '[',
          assertedAssignmentList(
            ordinary,
            $._asserted_assignment_element,
            assertedRest,
            choice($.rest_pattern, assertedRest),
          ),
          ']',
        );
      },

      _asserted_object_assignment_pattern: $ => {
        const property = choice(
          $.pair_pattern,
          $.object_assignment_pattern,
          alias(choice($.identifier, $._reserved_identifier), $.shorthand_property_identifier_pattern),
        );
        const rest = alias($._asserted_rest_pattern, $.rest_pattern);
        return prec('object', seq(
          '{',
          assertedAssignmentList(
            property,
            alias($._asserted_pair_pattern, $.pair_pattern),
            rest,
            optional(choice($.rest_pattern, rest)),
          ),
          '}',
        ));
      },

      _asserted_pair_pattern: $ => seq(
        field('key', $._property_name),
        ':',
        field('value', $._asserted_assignment_element),
      ),

      _asserted_rest_pattern: $ => seq(
        '...',
        alias($._asserted_assignment_target, $.as_expression),
      ),

      _asserted_assignment_element: $ => choice(
        $._asserted_assignment_lhs,
        alias($._asserted_assignment_default, $.assignment_pattern),
      ),

      _ordinary_assignment_default: $ => seq(
        field('left', $._lhs_expression),
        '=',
        field('right', $.expression),
      ),

      _asserted_assignment_default: $ => seq(
        field('left', $._asserted_assignment_lhs),
        '=',
        field('right', $.expression),
      ),

      _asserted_assignment_lhs: $ => choice(
        alias($._asserted_assignment_target, $.as_expression),
        $._asserted_destructuring_pattern,
      ),

      _asserted_assignment_target: $ => seq(
        choice($.identifier, $.member_expression, $.subscript_expression),
        'as',
        $.type,
      ),

      _augmented_assignment_lhs: ($, previous) => choice(previous, $.non_null_expression),

      _lhs_expression: ($, previous) => choice(previous, $.non_null_expression),

      primary_expression: ($, previous) => choice(
        previous,
        $.non_null_expression,
      ),

      // If the dialect is regular typescript, we exclude JSX expressions and
      // include type assertions. If the dialect is TSX, we do the opposite.
      expression: ($, previous) => {
        const choices = [
          $.as_expression,
          $.satisfies_expression,
          $.instantiation_expression,
          $.internal_module,
        ];

        if (dialect === 'typescript') {
          choices.push($.type_assertion);
          choices.push(...previous.members.filter((member) =>
            member.name !== '_jsx_element',
          ));
        } else if (dialect === 'tsx') {
          choices.push(...previous.members);
        } else {
          throw new Error(`Unknown dialect ${dialect}`);
        }

        return choice(...choices);
      },

      _jsx_start_opening_element: $ => seq(
        '<',
        optional(
          seq(
            choice(
              field('name', choice(
                $._jsx_identifier,
                $.jsx_namespace_name,
              )),
              seq(
                field('name', choice(
                  $.identifier,
                  alias($.nested_identifier, $.member_expression),
                )),
                field('type_arguments', optional($.type_arguments)),
              ),
            ),
            repeat(field('attribute', $._jsx_attribute)),
          ),
        ),
      ),

      // This rule is only referenced by expression when the dialect is 'tsx'
      jsx_opening_element: $ => prec.dynamic(-1, seq(
        $._jsx_start_opening_element,
        '>',
      )),

      // tsx only. See jsx_opening_element.
      jsx_self_closing_element: $ => prec.dynamic(-1, seq(
        $._jsx_start_opening_element,
        '/>',
      )),

      export_specifier: (_, previous) => seq(
        optional(choice('type', 'typeof')),
        previous,
      ),

      _import_identifier: $ => choice($.identifier, alias(choice('type', 'defer'), $.identifier)),

      import_specifier: $ => seq(
        optional(choice('type', 'typeof')),
        choice(
          field('name', $._import_identifier),
          seq(
            field('name', choice($._module_export_name, alias(choice('type', 'defer'), $.identifier))),
            'as',
            field('alias', $._import_identifier),
          ),
        ),
      ),

      _import_assertion: $ => seq('assert', $.object),

      import_clause: $ => choice(
        $.namespace_import,
        $.named_imports,
        seq(
          $._import_identifier,
          optional(seq(
            ',',
            choice(
              $.namespace_import,
              $.named_imports,
            ),
          )),
        ),
      ),

      _deferred_clause: $ => $.namespace_import,

      import_statement: $ => seq(
        'import',
        choice(
          seq('defer', alias($._deferred_clause, $.import_clause), $._from_clause),
          seq(optional(choice('type', 'typeof')), choice(
            seq($.import_clause, $._from_clause),
            $.import_require_clause,
            field('source', $.string),
          )),
        ),
        optional(choice($.import_attribute, alias($._import_assertion, $.import_attribute))),
        $._module_semicolon,
      ),

      export_statement: ($, previous) => choice(
        previous,
        seq('export', 'type', $._export_clause, $._module_semicolon),
        seq('export', '=', $.expression, $._semicolon),
        seq('export', 'as', 'namespace', $.identifier, $._semicolon),
      ),

      non_null_expression: $ => prec.left('unary', seq(
        $.expression, '!',
      )),

      // sloplint: `of` is a valid variable name. JS 0.25.0 allows it through
      // `alias('of', $.identifier)`, and this override dropped it, so
      // `for (var of;;) {}` failed.
      variable_declarator: $ => choice(
        seq(
          field('name', choice($.identifier, alias('of', $.identifier), $._destructuring_pattern)),
          field('type', optional($.type_annotation)),
          optional($._initializer),
        ),
        prec('declaration', seq(
          field('name', $.identifier),
          '!',
          field('type', $.type_annotation),
        )),
      ),

      method_signature: $ => seq(
        optional($.accessibility_modifier),
        optional('static'),
        optional($.override_modifier),
        optional('readonly'),
        optional('async'),
        optional(choice('get', 'set', '*')),
        field('name', $._property_name),
        optional('?'),
        $._call_signature,
      ),

      abstract_method_signature: $ => seq(
        optional($.accessibility_modifier),
        'abstract',
        optional($.override_modifier),
        optional(choice('get', 'set', '*')),
        field('name', $._property_name),
        optional('?'),
        $._call_signature,
      ),

      parenthesized_expression: $ => seq(
        '(',
        choice(
          seq($.expression, field('type', optional($.type_annotation))),
          $.sequence_expression,
        ),
        ')',
      ),

      _formal_parameter: $ => choice(
        $.required_parameter,
        $.optional_parameter,
      ),

      function_signature: $ => seq(
        optional('async'),
        'function',
        field('name', $.identifier),
        $._call_signature,
        choice($._semicolon, $._function_signature_automatic_semicolon),
      ),

      decorator: $ => seq(
        '@',
        choice(
          $.identifier,
          alias($.decorator_member_expression, $.member_expression),
          alias($.decorator_call_expression, $.call_expression),
          alias($.decorator_parenthesized_expression, $.parenthesized_expression),
        ),
      ),

      decorator_call_expression: $ => prec('call', seq(
        field('function', choice(
          $.identifier,
          alias($.decorator_member_expression, $.member_expression),
        )),
        optional(field('type_arguments', $.type_arguments)),
        field('arguments', $.arguments),
      )),

      // sloplint: JS 0.25 reserves `super`, so the identifier-only choice cannot parse
      // `@(super.decorate)` (the upstream corpus case fails with an ERROR node). A
      // parenthesized decorator takes any expression, as tree-sitter-typescript PR 357 does.
      decorator_parenthesized_expression: $ => seq(
        '(',
        $.expression,
        ')',
      ),

      class_body: $ => seq('{', repeat($._class_member), '}'),

      _ambient_class_body: $ => seq(
        '{',
        repeat($._class_member),
        $._ambient_comma_member,
        repeat(choice($._ambient_comma_member, $._class_member)),
        '}',
      ),

      _ambient_comma_member: $ => seq(
        choice($.method_signature, $.abstract_method_signature, $.public_field_definition),
        ',',
      ),

      _class_member: $ => choice(
        seq(
          repeat(field('decorator', $.decorator)),
          $.method_definition,
        ),
        // As it happens for functions, the semicolon insertion should not
        // happen if a block follows the closing paren, because then it's a
        // *definition*, not a declaration. Example:
        //     public foo()
        //     { <--- this brace made the method signature become a definition
        //     }
        // The same rule applies for functions and that's why we use
        // "_function_signature_automatic_semicolon".
        seq($.method_signature, $._function_signature_automatic_semicolon),
        seq($.index_signature, choice($._semicolon, ',')),
        $.class_static_block,
        seq(
          choice(
            $.abstract_method_signature,
            $.method_signature,
            $.public_field_definition,
          ),
          $._semicolon,
        ),
        ';',
      ),

      method_definition: $ => prec.left(seq(
        optional($.accessibility_modifier),
        optional('static'),
        optional($.override_modifier),
        optional('readonly'),
        optional('async'),
        optional(choice('get', 'set', '*')),
        field('name', $._property_name),
        optional('?'),
        $._call_signature,
        field('body', $.statement_block),
      )),

      statement: ($, previous) => choice(
        previous,
        alias($._type_alias_declaration_as, $.type_alias_declaration),
      ),
      declaration: ($, previous) => choice(
        previous,
        $.function_signature,
        $.abstract_class_declaration,
        $.module,
        prec('declaration', $.internal_module),
        $.type_alias_declaration,
        $.enum_declaration,
        $.interface_declaration,
        $.import_alias,
        $.ambient_declaration,
      ),

      type_assertion: $ => prec.left('unary', seq(
        $.type_arguments,
        $.expression,
      )),

      as_expression: $ => prec.left('binary', seq(
        $.expression,
        'as',
        choice('const', $.type),
      )),

      satisfies_expression: $ => prec.left('binary', seq(
        $.expression,
        'satisfies',
        $.type,
      )),

      instantiation_expression: $ => prec('instantiation', seq(
        $.expression,
        field('type_arguments', $.type_arguments),
      )),

      class_heritage: $ => choice(
        seq($.extends_clause, optional($.implements_clause)),
        $.implements_clause,
      ),

      import_require_clause: $ => seq(
        $.identifier,
        '=',
        'require',
        '(',
        field('source', $.string),
        ')',
      ),

      extends_clause: $ => seq(
        'extends',
        commaSep1($._extends_clause_single),
      ),

      _extends_clause_single: $ => prec('extends', seq(
        field('value', $.expression),
        field('type_arguments', optional($.type_arguments)),
      )),

      implements_clause: $ => seq(
        'implements',
        commaSep1($.type),
      ),

      ambient_declaration: $ => seq(
        'declare',
        choice(
          $.declaration,
          alias($._type_alias_declaration_as, $.type_alias_declaration),
          alias($._ambient_class, $.class_declaration),
          seq('global', $.statement_block),
          seq('module', '.', alias($.identifier, $.property_identifier), ':', $.type, $._semicolon),
        ),
      ),

      class: $ => prec('literal', seq(
        repeat(field('decorator', $.decorator)),
        'class',
        field('name', optional($._type_identifier)),
        field('type_parameters', optional(alias($._declaration_type_parameters, $.type_parameters))),
        optional($.class_heritage),
        field('body', $.class_body),
      )),

      abstract_class_declaration: $ => prec('declaration', seq(
        repeat(field('decorator', $.decorator)),
        'abstract',
        'class',
        field('name', $._type_identifier),
        field('type_parameters', optional(alias($._declaration_type_parameters, $.type_parameters))),
        optional($.class_heritage),
        field('body', $.class_body),
      )),

      class_declaration: $ => classDeclaration($, $.class_body),
      _ambient_class: $ => classDeclaration($, alias($._ambient_class_body, $.class_body)),

      module: $ => seq(
        'module',
        $._module,
      ),

      internal_module: $ => seq(
        'namespace',
        $._module,
      ),

      _module: $ => prec.right(seq(
        field('name', choice($.string, $._module_name, alias($._nested_module_name, $.nested_identifier))),
        // On .d.ts files "declare module foo" desugars to "declare module foo {}",
        // hence why it is optional here
        field('body', optional($.statement_block)),
      )),

      _module_name: $ => choice(
        $.identifier,
        alias(choice('as', 'satisfies'), $.identifier),
      ),

      _nested_module_name: $ => prec.left('member', seq(
        field('object', choice(
          $._module_name,
          alias($._nested_module_name, $.member_expression),
        )),
        '.',
        field('property', choice(
          reserved('properties', alias($.identifier, $.property_identifier)),
          alias(choice('as', 'satisfies'), $.property_identifier),
        )),
      )),

      import_alias: $ => seq(
        'import',
        $.identifier,
        '=',
        choice($.identifier, $.nested_identifier),
        $._semicolon,
      ),

      _type_module_name: $ => choice(reserved('type_name', $.identifier), alias(choice(...typeModuleKeywords), $.identifier)),

      _nested_type_module: $ => prec('member', seq(
        field('object', choice($._type_module_name, alias($._nested_type_module, $.member_expression))),
        '.',
        field('property', choice(
          reserved('properties', alias($.identifier, $.property_identifier)),
          alias(choice(...typedNameKeywords), $.property_identifier),
        )),
      )),

      nested_type_identifier: $ => prec('member', seq(
        field('module', choice($._type_module_name, alias($._nested_type_module, $.nested_identifier))),
        '.',
        field('name', $._type_identifier),
      )),

      interface_declaration: $ => seq(
        'interface',
        field('name', $._type_identifier),
        field('type_parameters', optional(alias($._declaration_type_parameters, $.type_parameters))),
        optional($.extends_type_clause),
        field('body', alias($.object_type, $.interface_body)),
      ),

      extends_type_clause: $ => seq(
        'extends',
        commaSep1(field('type', choice(
          $._type_identifier,
          $.nested_type_identifier,
          $.generic_type,
        ))),
      ),

      enum_declaration: $ => seq(
        optional('const'),
        'enum',
        field('name', $.identifier),
        field('body', $.enum_body),
      ),

      enum_body: $ => seq(
        '{',
        optional(seq(
          sepBy1(',', choice(
            field('name', $._property_name),
            $.enum_assignment,
          )),
          optional(','),
        )),
        '}',
      ),

      enum_assignment: $ => seq(
        field('name', $._property_name),
        $._initializer,
      ),

      type_alias_declaration: $ => typeAliasDeclaration($, choice(
        reserved('type_alias_name', alias($.identifier, $.type_identifier)),
        alias(choice(...typeAliasNameKeywords), $.type_identifier),
      )),
      _type_alias_declaration_as: $ => typeAliasDeclaration($, alias('as', $.type_identifier)),

      accessibility_modifier: _ => choice(
        'public',
        'private',
        'protected',
      ),

      override_modifier: _ => 'override',

      required_parameter: $ => seq(
        $._parameter_name,
        field('type', optional($.type_annotation)),
        optional($._initializer),
      ),

      optional_parameter: $ => seq(
        $._parameter_name,
        '?',
        field('type', optional($.type_annotation)),
        optional($._initializer),
      ),

      _parameter_name: $ => seq(
        repeat(field('decorator', $.decorator)),
        optional($.accessibility_modifier),
        optional($.override_modifier),
        optional('readonly'),
        field('pattern', choice($.pattern, $.this)),
      ),

      omitting_type_annotation: $ => seq('-?:', $.type),
      adding_type_annotation: $ => seq('+?:', $.type),
      opting_type_annotation: $ => seq('?:', $.type),
      type_annotation: $ => seq(
        ':',
        $.type,
      ),

      // Oh boy
      // The issue is these special type queries need a lower relative precedence than the normal ones,
      // since these are used in type annotations whereas the other ones are used where `typeof` is
      // required beforehand. This allows for parsing of annotations such as
      // foo: import('x').y.z;
      // but was a nightmare to get working.
      _type_query_member_expression_in_type_annotation: $ => seq(
        field('object', choice(
          alias($._type_query_member_expression_in_type_annotation, $.member_expression),
          alias($._type_query_call_expression_in_type_annotation, $.call_expression),
          alias($._type_query_import_call_expression_in_type_annotation, $.call_expression),
        )),
        '.',
        // sloplint: reserved('properties') as in the JS member_expression, so that
        // `import('x').default` is a valid type.
        field('property', choice(
          $.private_property_identifier,
          reserved('properties', alias($.identifier, $.property_identifier)),
        )),
      ),
      _type_query_import_call_expression_in_type_annotation: $ => seq(
        field('function', $.import),
        field('arguments', $.arguments),
      ),
      _type_query_call_expression_in_type_annotation: $ => seq(
        field('function', choice(
          alias($._type_query_member_expression_in_type_annotation, $.member_expression),
        )),
        field('arguments', $.arguments),
      ),

      asserts: $ => seq(
        'asserts',
        choice(
          alias($._asserted_type_predicate, $.type_predicate),
          predicateName($, reserved('asserted_predicate_name', $.identifier)),
        ),
      ),

      asserts_annotation: $ => seq(
        seq(':', $.asserts),
      ),

      type: $ => choice(
        $.primary_type,
        $.function_type,
        $.readonly_type,
        $.constructor_type,
        $.infer_type,
        prec(-1, alias($._type_query_call_expression_in_type_annotation, $.call_expression)),
        prec(-1, alias($._type_query_import_call_expression_in_type_annotation, $.call_expression)),
      ),

      _tuple_rest_label: $ => seq('...', tupleLabel($)),

      tuple_parameter: $ => seq(
        field('name', choice(tupleLabel($), alias($._tuple_rest_label, $.rest_pattern))),
        field('type', $.type_annotation),
      ),

      optional_tuple_parameter: $ => seq(
        field('name', tupleLabel($)),
        '?',
        field('type', $.type_annotation),
      ),

      optional_type: $ => seq($.type, '?'),
      rest_type: $ => seq('...', $.type),

      _tuple_type_member: $ => choice(
        alias($.tuple_parameter, $.required_parameter),
        alias($.optional_tuple_parameter, $.optional_parameter),
        $.optional_type,
        $.rest_type,
        $.type,
      ),

      constructor_type: $ => prec.left(seq(
        optional('abstract'),
        'new',
        field('type_parameters', optional($.type_parameters)),
        field('parameters', $.formal_parameters),
        '=>',
        field('type', $.type),
      )),

      primary_type: $ => choice(
        $.parenthesized_type,
        $.predefined_type,
        $._type_identifier,
        $.nested_type_identifier,
        prec(-1, alias($._type_query_member_expression_in_type_annotation, $.member_expression)),
        $.generic_type,
        $.object_type,
        $.array_type,
        $.tuple_type,
        $.flow_maybe_type,
        $.type_query,
        $.index_type_query,
        alias($.this, $.this_type),
        $.existential_type,
        $.literal_type,
        $.lookup_type,
        $.conditional_type,
        $.template_literal_type,
        $.intersection_type,
        $.union_type,
        'const',
      ),

      template_type: $ => seq('${', choice($.primary_type, $.infer_type), '}'),

      template_literal_type: $ => seq(
        '`',
        repeat(choice(
          alias($._template_chars, $.string_fragment),
          alias($._template_escape_sequence, $.escape_sequence),
          $.template_type,
        )),
        '`',
      ),

      infer_type: $ => prec.right(seq(
        'infer',
        $._type_identifier,
        optional(seq(
          'extends',
          $.type,
        )),
      )),

      conditional_type: $ => conditionalType($, $.type),

      generic_type: $ => prec('call', seq(
        field('name', choice(
          $._type_identifier,
          $.nested_type_identifier,
          alias($._type_query_member_expression_in_type_annotation, $.member_expression),
        )),
        field('type_arguments', $.type_arguments),
      )),

      type_predicate: $ => seq(
        field('name', predicateName($, reserved('type_name', $.identifier))),
        'is',
        field('type', $.type),
      ),

      _asserted_type_predicate: $ => seq(
        field('name', predicateName($, reserved('asserted_predicate_name', $.identifier))),
        'is',
        field('type', $.type),
      ),

      type_predicate_annotation: $ => seq(
        seq(':', $.type_predicate),
      ),

      // Type query expressions are more restrictive than regular expressions
      _type_query_member_expression: $ => seq(
        field('object', choice(
          reserved('type_query', $.identifier),
          $.this,
          alias($._type_query_subscript_expression, $.subscript_expression),
          alias($._type_query_member_expression, $.member_expression),
          alias($._type_query_call_expression, $.call_expression),
          alias($._type_query_import_call_expression, $.call_expression),
        )),
        choice('.', alias($.optional_chain, '?.')),
        // sloplint: reserved('properties') as in the JS member_expression, so that
        // `typeof Map.prototype.delete` is a valid type.
        field('property', choice(
          $.private_property_identifier,
          reserved('properties', alias($.identifier, $.property_identifier)),
        )),
      ),
      _type_query_subscript_expression: $ => seq(
        field('object', choice(
          reserved('type_query', $.identifier),
          $.this,
          alias($._type_query_subscript_expression, $.subscript_expression),
          alias($._type_query_member_expression, $.member_expression),
          alias($._type_query_call_expression, $.call_expression),
          alias($._type_query_import_call_expression, $.call_expression),
        )),
        optional(alias($.optional_chain, '?.')),
        '[', field('index', choice($.predefined_type, $.string, $.number)), ']',
      ),
      _type_query_import_call_expression: $ => seq(
        field('function', $.import),
        field('arguments', $.arguments),
      ),
      _type_query_call_expression: $ => seq(
        field('function', choice(
          reserved('type_query', $.identifier),
          alias($._type_query_member_expression, $.member_expression),
          alias($._type_query_subscript_expression, $.subscript_expression),
        )),
        field('arguments', $.arguments),
      ),
      _type_query_instantiation_expression: $ => seq(
        field('function', choice(
          $.import,
          reserved('type_query', $.identifier),
          alias($._type_query_member_expression, $.member_expression),
          alias($._type_query_subscript_expression, $.subscript_expression),
        )),
        field('type_arguments', $.type_arguments),
      ),
      type_query: $ => prec.right(seq(
        'typeof',
        choice(
          alias($._type_query_subscript_expression, $.subscript_expression),
          alias($._type_query_member_expression, $.member_expression),
          alias($._type_query_import_call_expression, $.call_expression),
          alias($._type_query_call_expression, $.call_expression),
          alias($._type_query_instantiation_expression, $.instantiation_expression),
          reserved('type_query', $.identifier),
          $.this,
        ),
      )),

      index_type_query: $ => seq(
        'keyof',
        $.primary_type,
      ),

      lookup_type: $ => seq(
        $.primary_type,
        '[',
        $.type,
        ']',
      ),

      mapped_type_clause: $ => seq(
        field('name', $._type_identifier),
        'in',
        field('type', $.type),
        optional(seq('as', field('alias', $.type))),
      ),

      literal_type: $ => choice(
        alias($._number, $.unary_expression),
        $.number,
        $.string,
        $.true,
        $.false,
        $.null,
        $.undefined,
      ),

      _number: $ => prec.left(1, seq(
        field('operator', choice('-', '+')),
        field('argument', $.number),
      )),

      existential_type: _ => '*',

      flow_maybe_type: $ => prec.right(seq('?', $.primary_type)),

      _qualified_super_name: $ => prec('member', seq(
        field('object', choice(
          alias($.super, $.identifier),
          alias($._qualified_super_name, $.member_expression),
        )),
        '.',
        field('property', reserved('properties', alias($.identifier, $.property_identifier))),
      )),

      _grouped_query_arguments: $ => seq(
        alias(token.immediate(/[^\S\r\n\u2028\u2029]*</), '<'),
        commaSep1($.type),
        optional(','),
        '>',
      ),

      _qualified_super_instantiation: $ => seq(
        field('function', alias($._qualified_super_name, $.member_expression)),
        field('type_arguments', alias($._grouped_query_arguments, $.type_arguments)),
      ),

      _qualified_super_query: $ => seq(
        'typeof',
        choice(
          alias($._qualified_super_name, $.member_expression),
          alias($._qualified_super_instantiation, $.instantiation_expression),
        ),
      ),

      _grouped_query_operand: $ => choice(
        alias($._qualified_super_query, $.type_query),
        alias($._grouped_query_array, $.array_type),
        alias($._grouped_query_lookup, $.lookup_type),
      ),

      _grouped_query_bracket: _ => token.immediate(/[^\S\r\n\u2028\u2029]*\[/),
      _grouped_query_array: $ => seq($._grouped_query_operand, alias($._grouped_query_bracket, '['), ']'),
      _grouped_query_lookup: $ => seq($._grouped_query_operand, alias($._grouped_query_bracket, '['), $.type, ']'),

      _grouped_query_type: $ => choice(
        $._grouped_query_operand,
        alias($._grouped_query_union, $.union_type),
        alias($._grouped_query_intersection, $.intersection_type),
        alias($._grouped_query_conditional, $.conditional_type),
      ),

      _grouped_query_union: $ => prec.left(seq($._grouped_query_type, '|', $.type)),
      _grouped_query_intersection: $ => prec.left(seq($._grouped_query_type, '&', $.type)),
      _grouped_query_conditional: $ => conditionalType($, $._grouped_query_type),

      parenthesized_type: $ => seq('(', choice($.type, $._grouped_query_type), ')'),

      predefined_type: _ => choice(
        'any',
        'number',
        'boolean',
        'bigint',
        'string',
        'symbol',
        alias(seq('unique', 'symbol'), 'unique symbol'),
        'void',
        'unknown',
        'never',
        'object',
      ),

      type_arguments: $ => seq(
        '<',
        commaSep1($.type),
        optional(','),
        '>',
      ),

      object_type: $ => {
        const signature = choice(
          $.property_signature,
          $.call_signature,
          $.construct_signature,
          $.index_signature,
          $.method_signature,
        );
        const member = choice(
          signature,
          alias($._untyped_property_signature, $.property_signature),
        );
        const separator = choice(',', $._semicolon);
        return seq(
          choice('{', '{|'),
          optional(seq(
            optional(choice(',', ';')),
            repeat(choice(
              seq(member, separator),
              seq(signature, $._type_member_automatic_semicolon),
            )),
            member,
            optional(separator),
          )),
          choice('}', '|}'),
        );
      },

      call_signature: $ => $._call_signature,

      _untyped_property_signature: propertySignatureName,

      property_signature: $ => seq(
        propertySignatureName($),
        field('type', $.type_annotation),
      ),

      _call_signature: $ => seq(
        field('type_parameters', optional($.type_parameters)),
        field('parameters', $.formal_parameters),
        field('return_type', optional(
          choice($.type_annotation, $.asserts_annotation, $.type_predicate_annotation),
        )),
      ),

      _declaration_type_parameters: $ => seq(
        '<', commaSep1(alias($._declaration_type_parameter, $.type_parameter)), optional(','), '>',
      ),

      _declaration_type_parameter: $ => seq(
        choice(
          seq(optional(choice('const', 'in', 'out', seq('in', 'out'))), field('name', $._type_identifier), field('constraint', optional($.constraint))),
          seq(optional('in'), field('name', alias('out', $.type_identifier))),
        ),
        field('value', optional($.default_type)),
      ),

      type_parameters: $ => seq(
        '<', commaSep1($.type_parameter), optional(','), '>',
      ),

      type_parameter: $ => seq(
        optional('const'),
        field('name', $._type_identifier),
        field('constraint', optional($.constraint)),
        field('value', optional($.default_type)),
      ),

      default_type: $ => seq(
        '=',
        $.type,
      ),

      constraint: $ => seq(
        choice('extends', ':'),
        $.type,
      ),

      construct_signature: $ => seq(
        optional('abstract'),
        'new',
        field('type_parameters', optional($.type_parameters)),
        field('parameters', $.formal_parameters),
        field('type', optional($.type_annotation)),
      ),

      index_signature: $ => seq(
        optional(
          seq(
            field('sign', optional(choice('-', '+'))),
            'readonly',
          ),
        ),
        '[',
        choice(
          seq(
            field('name', choice(
              $.identifier,
              alias($._reserved_identifier, $.identifier),
            )),
            ':',
            field('index_type', $.type),
          ),
          $.mapped_type_clause,
        ),
        ']',
        field('type', choice(
          $.type_annotation,
          $.omitting_type_annotation,
          $.adding_type_annotation,
          $.opting_type_annotation,
        )),
      ),

      array_type: $ => seq(
        $.primary_type,
        '[', ']',
      ),
      tuple_type: $ => seq(
        '[', commaSep($._tuple_type_member), optional(','), ']',
      ),
      readonly_type: $ => seq('readonly', $.type),

      union_type: $ => prec.left(seq(optional($.type), '|', $.type)),
      intersection_type: $ => prec.left(seq(optional($.type), '&', $.type)),

      function_type: $ => prec.left(seq(
        field('type_parameters', optional($.type_parameters)),
        field('parameters', $.formal_parameters),
        '=>',
        field('return_type', choice($.type, $.asserts, $.type_predicate)),
      )),

      _type_identifier: $ => choice(
        alias($.identifier, $.type_identifier),
        alias(choice(...typedNameKeywords), $.type_identifier),
      ),

      _reserved_identifier: (_, previous) => choice(
        'accessor',
        'declare',
        'namespace',
        'type',
        'public',
        'private',
        'protected',
        'override',
        'readonly',
        'module',
        'any',
        'number',
        'boolean',
        'string',
        'symbol',
        'export',
        'object',
        'never',
        'unknown',
        'new',
        'abstract',
        previous,
      ),
    },
  });
}

/**
 * Creates a rule to match one or more of the rules separated by a comma
 *
 * @param {RuleOrLiteral} rule
 *
 * @return {SeqRule}
 *
 */
function commaSep1(rule) {
  return sepBy1(',', rule);
}

/**
 * Creates a rule to optionally match one or more of the rules separated by a comma
 *
 * @param {RuleOrLiteral} rule
 *
 * @return {SeqRule}
 *
 */
function commaSep(rule) {
  return sepBy(',', rule);
}

/**
 * Creates a rule to optionally match one or more of the rules separated by a separator
 *
 * @param {RuleOrLiteral} sep
 *
 * @param {RuleOrLiteral} rule
 *
 * @return {ChoiceRule}
 */
function sepBy(sep, rule) {
  return optional(sepBy1(sep, rule));
}

/**
 * Creates a rule to match one or more of the rules separated by a separator
 *
 * @param {RuleOrLiteral} sep
 *
 * @param {RuleOrLiteral} rule
 *
 * @return {SeqRule}
 */
function sepBy1(sep, rule) {
  return seq(rule, repeat(seq(sep, rule)));
}
