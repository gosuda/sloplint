#[test]
fn unknown_annotation_pointer_field_is_not_a_method() {
    fn struct_field(root: tree_sitter::Node<'_>, index: u32) -> tree_sitter::Node<'_> {
        let mut cursor = root.walk();
        let specifier = root
            .named_children(&mut cursor)
            .find(|child| child.kind() == "struct_specifier")
            .expect("struct specifier");
        let member = specifier
            .child_by_field_name("body")
            .expect("body")
            .named_child(index)
            .expect("member");
        assert_eq!(
            member.kind(),
            "field_declaration",
            "sexp: {}",
            root.to_sexp()
        );
        member
    }
    fn child<'tree>(
        node: tree_sitter::Node<'tree>,
        field: &str,
        kind: &str,
    ) -> tree_sitter::Node<'tree> {
        let child = node.child_by_field_name(field).expect(field);
        assert_eq!(child.kind(), kind, "sexp: {}", node.to_sexp());
        child
    }
    fn declarator<'tree>(
        mut node: tree_sitter::Node<'tree>,
        kinds: &[&str],
    ) -> tree_sitter::Node<'tree> {
        for &kind in kinds {
            node = child(node, "declarator", kind);
        }
        node
    }
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    for source in [
        "struct S { int mutex; void *counter UNKNOWN_ANNOTATION(mutex); };\n",
        "struct S { int mutex; int *counter UNKNOWN_ANNOTATION(mutex); };\n",
    ] {
        let tree = parser.parse(source, None).expect("parser returns a tree");
        let root = tree.root_node();
        assert!(root.has_error(), "sexp: {}", root.to_sexp());
    }
    let source = concat!(
        "#define LIB_CALL\n",
        "using Key = int;\n",
        "struct S { void *LIB_CALL work(Key); };\n",
    );
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    assert!(!root.has_error(), "sexp: {}", root.to_sexp());
    let work_field = struct_field(root, 0);
    let work_type = work_field.child_by_field_name("type").expect("type");
    assert_eq!(&source[work_type.byte_range()], "void");
    let work_function = declarator(work_field, &["pointer_declarator", "function_declarator"]);
    let work_name = child(work_function, "declarator", "field_identifier");
    assert_eq!(&source[work_name.byte_range()], "work");
    let parameters = work_function
        .child_by_field_name("parameters")
        .expect("parameters");
    let parameter = parameters.named_child(0).expect("parameter");
    assert_eq!(parameter.kind(), "parameter_declaration");
    let parameter_type = parameter.child_by_field_name("type").expect("type");
    assert_eq!(&source[parameter_type.byte_range()], "Key");
    let guarded_source = concat!(
        "#define TSA_GUARDED_BY(x)\n",
        "struct S { int mutex; int *p TSA_GUARDED_BY(mutex); };\n",
    );
    let guarded_tree = parser
        .parse(guarded_source, None)
        .expect("parser returns a tree");
    let guarded_root = guarded_tree.root_node();
    assert!(
        !guarded_root.has_error(),
        "sexp: {}",
        guarded_root.to_sexp()
    );
    let guarded_field = struct_field(guarded_root, 1);
    let guarded_type = guarded_field.child_by_field_name("type").expect("type");
    assert_eq!(&guarded_source[guarded_type.byte_range()], "int");
    let guarded_name = declarator(guarded_field, &["pointer_declarator", "field_identifier"]);
    assert_eq!(&guarded_source[guarded_name.byte_range()], "p");
}

// `MACRO(args) { members };` inside a class accepts every member shape the
// braced-macro member list models: bit-fields, friend declarations, access
// specifiers, and plain declarations.
#[test]
fn macro_braced_member_shapes_parse() {
    let source = concat!(
        "struct Widget {\n",
        "  PRIVILEGED_MEMBERS(int tag) {\n",
        "    int flags : 3;\n",
        "    friend class Helper;\n",
        "  public:\n",
        "    int value;\n",
        "  };\n",
        "};\n",
    );
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let sexp = tree.root_node().to_sexp();
    assert!(
        !tree.root_node().has_error() && !sexp.contains("MISSING"),
        "must parse clean, sexp: {sexp}"
    );
    for needle in [
        "macro_braced_declaration",
        "bitfield_clause",
        "friend_declaration",
    ] {
        assert!(sexp.contains(needle), "missing {needle}, sexp: {sexp}");
    }
}

// `S() { this->x = 1; };` in member position is a constructor, not a
// braced macro — even with the trailing `;`. The same `NAME() { ... }`
// at file scope cannot be a constructor, so the loose declaration form
// claims it as a macro.
#[test]
fn empty_paren_braced_decl_ctor_vs_macro() {
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");

    let member = "struct S {\n  S() { this->x = 1; };\n};\n";
    let tree = parser.parse(member, None).expect("parser returns a tree");
    let sexp = tree.root_node().to_sexp();
    assert!(
        !tree.root_node().has_error() && !sexp.contains("MISSING"),
        "ctor must parse clean, sexp: {sexp}"
    );
    assert!(
        sexp.contains("function_definition") && !sexp.contains("macro_braced_declaration"),
        "member S(){{}} must stay a function_definition, sexp: {sexp}"
    );

    let file = "WIDGET() {\n  int make();\n};\n";
    let tree = parser.parse(file, None).expect("parser returns a tree");
    let sexp = tree.root_node().to_sexp();
    assert!(
        !tree.root_node().has_error() && !sexp.contains("MISSING"),
        "file-scope empty macro must parse clean, sexp: {sexp}"
    );
    assert!(
        sexp.contains("macro_braced_declaration"),
        "file-scope NAME() {{}} must read as macro_braced_declaration, sexp: {sexp}"
    );
}

#[test]
fn ordinary_names_keep_their_roles() {
    let source = concat!(
        "using Key = int;\n",
        "struct CC {};\n",
        "CC* make();\n",
        "struct S { int OTHER_CALL(Key); };\n",
        "int source();\n",
        "int DATA_CALL(int);\n",
        "void f(){DATA_CALL(source());}\n",
    );
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    assert!(!root.has_error());

    let text = |node: tree_sitter::Node<'_>| &source[node.byte_range()];
    fn field<'tree>(node: tree_sitter::Node<'tree>, name: &str) -> tree_sitter::Node<'tree> {
        node.child_by_field_name(name).expect(name)
    }

    let mut cursor = root.walk();
    let cc_declaration = root
        .named_children(&mut cursor)
        .find(|child| child.kind() == "declaration" && text(field(*child, "type")) == "CC")
        .expect("CC declaration");
    let cc_type = field(cc_declaration, "type");
    let make_declarator = field(field(cc_declaration, "declarator"), "declarator");
    let make = field(make_declarator, "declarator");

    let mut cursor = root.walk();
    let struct_s = root
        .named_children(&mut cursor)
        .find(|child| {
            child.kind() == "struct_specifier"
                && child
                    .child_by_field_name("name")
                    .is_some_and(|name| text(name) == "S")
        })
        .expect("struct S");
    let member = struct_s
        .child_by_field_name("body")
        .expect("body")
        .named_child(0)
        .expect("member");
    let other_call_declarator = field(member, "declarator");
    let other_call = field(other_call_declarator, "declarator");
    let key_type = field(
        field(other_call_declarator, "parameters")
            .named_child(0)
            .expect("parameter"),
        "type",
    );

    let mut cursor = root.walk();
    let definition = root
        .named_children(&mut cursor)
        .find(|child| child.kind() == "function_definition")
        .expect("f definition");
    let statement = definition
        .child_by_field_name("body")
        .expect("body")
        .named_child(0)
        .expect("statement");
    let data_call_expression = statement.named_child(0).expect("call");
    let data_call = field(data_call_expression, "function");
    let source_call_expression = field(data_call_expression, "arguments")
        .named_child(0)
        .expect("inner call");
    let source_call = field(source_call_expression, "function");

    for (node, kind, name) in [
        (cc_type, "type_identifier", "CC"),
        (make_declarator, "function_declarator", "make()"),
        (make, "identifier", "make"),
        (
            other_call_declarator,
            "function_declarator",
            "OTHER_CALL(Key)",
        ),
        (other_call, "field_identifier", "OTHER_CALL"),
        (key_type, "type_identifier", "Key"),
        (
            data_call_expression,
            "call_expression",
            "DATA_CALL(source())",
        ),
        (data_call, "identifier", "DATA_CALL"),
        (source_call_expression, "call_expression", "source()"),
        (source_call, "identifier", "source"),
    ] {
        assert_eq!(node.kind(), kind);
        assert_eq!(text(node), name);
    }
}

// `operator[]` is not a lambda capture, and `operator()([]{...})` still
// sees the real lambda — the probe must not let the operator keyword
// suppress captures that follow other tokens.
#[test]
fn operator_brackets_vs_lambda_captures() {
    for (source, want_macro) in [
        (
            "struct S {\n  MACRO(int t) {\n    int operator[](int i) { return t[i]; }\n  };\n};\n",
            true,
        ),
        (
            "void f(void) {\n  Widget{factory.operator()([] { return 1; })};\n}\n",
            false,
        ),
    ] {
        let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&language).expect("cpp language loads");
        let tree = parser.parse(source, None).expect("parser returns a tree");
        let sexp = tree.root_node().to_sexp();
        assert!(
            !tree.root_node().has_error() && !sexp.contains("MISSING"),
            "must parse clean, sexp: {sexp}"
        );
        if want_macro {
            assert!(
                sexp.contains("macro_braced_declaration"),
                "must claim the macro, sexp: {sexp}"
            );
        } else {
            assert!(
                !sexp.contains("macro_braced"),
                "must stay a braced init, sexp: {sexp}"
            );
        }
    }
}

// Comments are legal inside an operator name: `operator /*c*/ []` must
// still suppress lambda marking on its `]` so the enclosing macro body
// binds, while a division `/` after `operator` clears the flag.
#[test]
fn operator_comment_brackets_vs_division() {
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");

    let source = concat!(
        "struct S {\n",
        "  MACRO(int t) {\n",
        "    int operator /*c*/ [](int i) { return t[i]; }\n",
        "    int operator // line\n",
        "      [](int i) { return t[i]; }\n",
        "    int operator /(int i) { return t[i]; }\n",
        "  };\n",
        "};\n",
    );
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let sexp = tree.root_node().to_sexp();
    assert!(
        !tree.root_node().has_error() && !sexp.contains("MISSING"),
        "commented operator[] must parse clean, sexp: {sexp}"
    );
    assert!(
        sexp.contains("macro_braced_declaration"),
        "must claim the macro, sexp: {sexp}"
    );
}

// `#ifdef`-guarded `WIDGET() { member-only content };` binds the loose
// braced decl at file, namespace, and statement scope — the inherited
// un-suffixed preproc arms take `_block_item`, so the child grammar
// re-declares them with the loose variant added.
#[test]
fn ifdef_guarded_empty_paren_braced_macro() {
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");

    let source = concat!(
        "#ifdef FLAG\n",
        "WIDGET() { int bits: 3; };\n",
        "#endif\n",
        "namespace N {\n",
        "#ifdef FLAG\n",
        "WIDGET() { int bits: 3; };\n",
        "#endif\n",
        "}\n",
        "void f() {\n",
        "#ifdef FLAG\n",
        "  WIDGET() { int bits: 3; };\n",
        "#endif\n",
        "}\n",
    );
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let sexp = tree.root_node().to_sexp();
    assert!(
        !tree.root_node().has_error() && !sexp.contains("MISSING"),
        "guarded empty-paren macros must parse clean, sexp: {sexp}"
    );
    assert!(
        sexp.matches("macro_braced_declaration").count() == 3,
        "all three guarded macros must bind, sexp: {sexp}"
    );
}

// `WIDGET() { int bits : 3; };` inside a function body takes the
// paren-required member read (`macro_braced_declaration`): the bitfield
// is not a statement, so `macro_braced_statement` can't claim it and
// the base grammar errors. Bare `NAME {` keeps the statement read —
// the paren form never steals `ON_SCOPE_EXIT { cleanup(); };`.
#[test]
fn paren_braced_decl_at_statement_scope() {
    let source = concat!(
        "void f() {\n",
        "  WIDGET() { int bits : 3; };\n",
        "  ON_SCOPE_EXIT { cleanup(); };\n",
        "}\n",
    );
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let sexp = tree.root_node().to_sexp();
    assert!(
        !tree.root_node().has_error() && !sexp.contains("MISSING"),
        "must parse clean, sexp: {sexp}"
    );
    assert!(
        sexp.contains("macro_braced_declaration") && sexp.contains("bitfield_clause"),
        "paren form must read as member decl, sexp: {sexp}"
    );
    assert!(
        sexp.contains("macro_braced_statement"),
        "bare NAME block must stay a statement macro, sexp: {sexp}"
    );
}

#[test]
fn ms_call_name_usable_as_field_method_type_and_modifier() {
    fn parse(parser: &mut tree_sitter::Parser, source: &str) -> tree_sitter::Tree {
        let tree = parser.parse(source, None).expect("parser returns a tree");
        assert!(!tree.root_node().has_error(), "source must parse clean");
        tree
    }
    fn named<'a>(node: tree_sitter::Node<'a>, index: u32) -> tree_sitter::Node<'a> {
        node.named_child(index)
            .unwrap_or_else(|| panic!("named child {index}"))
    }
    fn field<'a>(node: tree_sitter::Node<'a>, name: &str) -> tree_sitter::Node<'a> {
        node.child_by_field_name(name)
            .unwrap_or_else(|| panic!("field {name}"))
    }
    fn only_direct<'a>(node: tree_sitter::Node<'a>, kind: &str) -> tree_sitter::Node<'a> {
        let mut cursor = node.walk();
        let mut children = node
            .named_children(&mut cursor)
            .filter(|child| child.kind() == kind);
        let only = children
            .next()
            .unwrap_or_else(|| panic!("missing {kind} child"));
        assert!(children.next().is_none(), "multiple {kind} children");
        only
    }
    fn only_field<'a>(node: tree_sitter::Node<'a>, name: &str) -> tree_sitter::Node<'a> {
        let mut cursor = node.walk();
        let mut children = node.children_by_field_name(name, &mut cursor);
        let only = children
            .next()
            .unwrap_or_else(|| panic!("missing {name} field"));
        assert!(children.next().is_none(), "multiple {name} fields");
        only
    }
    fn no_direct(node: tree_sitter::Node<'_>, kind: &str) {
        let mut cursor = node.walk();
        assert!(
            node.named_children(&mut cursor)
                .all(|child| child.kind() != kind),
            "unexpected {kind} child"
        );
    }
    fn text<'s>(source: &'s str, node: tree_sitter::Node<'_>) -> &'s str {
        &source[node.byte_range()]
    }
    fn member<'a>(struct_specifier: tree_sitter::Node<'a>) -> tree_sitter::Node<'a> {
        let body = field(struct_specifier, "body");
        assert_eq!(body.named_child_count(), 1, "one member");
        let declaration = named(body, 0);
        assert_eq!(declaration.kind(), "field_declaration");
        declaration
    }
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    {
        let source = "struct S { int STDMETHODCALLTYPE; };\n";
        let tree = parse(&mut parser, source);
        let root = tree.root_node();
        assert_eq!(root.named_child_count(), 1);
        let declaration = member(named(root, 0));
        no_direct(declaration, "ms_call_modifier");
        let type_node = field(declaration, "type");
        assert_eq!(type_node.kind(), "primitive_type");
        assert_eq!(text(source, type_node), "int");
        let declarator = only_field(declaration, "declarator");
        assert_eq!(declarator.kind(), "field_identifier");
        assert_eq!(text(source, declarator), "STDMETHODCALLTYPE");
    }
    {
        let source = "using Key = int;\nstruct S { int STDMETHODCALLTYPE(Key); };\n";
        let tree = parse(&mut parser, source);
        let root = tree.root_node();
        assert_eq!(root.named_child_count(), 2);
        let declaration = member(named(root, 1));
        no_direct(declaration, "ms_call_modifier");
        let type_node = field(declaration, "type");
        assert_eq!(type_node.kind(), "primitive_type");
        assert_eq!(text(source, type_node), "int");
        let declarator = only_field(declaration, "declarator");
        assert_eq!(declarator.kind(), "function_declarator");
        let name = field(declarator, "declarator");
        assert_eq!(name.kind(), "field_identifier");
        assert_eq!(text(source, name), "STDMETHODCALLTYPE");
        let parameters = field(declarator, "parameters");
        assert_eq!(parameters.named_child_count(), 1);
        let parameter = named(parameters, 0);
        assert_eq!(parameter.kind(), "parameter_declaration");
        let parameter_type = field(parameter, "type");
        assert_eq!(parameter_type.kind(), "type_identifier");
        assert_eq!(text(source, parameter_type), "Key");
    }
    {
        let source = "struct STDMETHODCALLTYPE {};\nstruct S { STDMETHODCALLTYPE f(); };\n";
        let tree = parse(&mut parser, source);
        let root = tree.root_node();
        assert_eq!(root.named_child_count(), 2);
        let first = named(root, 0);
        let struct_name = field(first, "name");
        assert_eq!(struct_name.kind(), "type_identifier");
        assert_eq!(text(source, struct_name), "STDMETHODCALLTYPE");
        let empty_body = field(first, "body");
        assert_eq!(empty_body.named_child_count(), 0);
        let declaration = member(named(root, 1));
        no_direct(declaration, "ms_call_modifier");
        let type_node = field(declaration, "type");
        assert_eq!(type_node.kind(), "type_identifier");
        assert_eq!(text(source, type_node), "STDMETHODCALLTYPE");
        let declarator = only_field(declaration, "declarator");
        assert_eq!(declarator.kind(), "function_declarator");
        let name = field(declarator, "declarator");
        assert_eq!(name.kind(), "field_identifier");
        assert_eq!(text(source, name), "f");
        let parameters = field(declarator, "parameters");
        assert_eq!(parameters.named_child_count(), 0);
    }
    {
        let source = "int STDMETHODCALLTYPE f(int);\n";
        let tree = parse(&mut parser, source);
        let root = tree.root_node();
        assert_eq!(root.named_child_count(), 1);
        let declaration = named(root, 0);
        assert_eq!(declaration.kind(), "declaration");
        let type_node = field(declaration, "type");
        assert_eq!(type_node.kind(), "primitive_type");
        assert_eq!(text(source, type_node), "int");
        let mut cursor = declaration.walk();
        let mut declarators = declaration.children_by_field_name("declarator", &mut cursor);
        let modifier = declarators.next().expect("ms_call_modifier declarator");
        assert_eq!(modifier.kind(), "ms_call_modifier");
        assert_eq!(text(source, modifier), "STDMETHODCALLTYPE");
        let function = declarators.next().expect("function_declarator declarator");
        assert_eq!(function.kind(), "function_declarator");
        assert!(declarators.next().is_none(), "extra declarator");
        let name = field(function, "declarator");
        assert_eq!(name.kind(), "identifier");
        assert_eq!(text(source, name), "f");
        let parameters = field(function, "parameters");
        assert_eq!(parameters.named_child_count(), 1);
        let parameter = named(parameters, 0);
        assert_eq!(parameter.kind(), "parameter_declaration");
        let parameter_type = field(parameter, "type");
        assert_eq!(parameter_type.kind(), "primitive_type");
        assert_eq!(text(source, parameter_type), "int");
    }
    {
        let source = "struct S { int STDMETHODCALLTYPE f(int n); };\n";
        let tree = parse(&mut parser, source);
        let root = tree.root_node();
        assert_eq!(root.named_child_count(), 1);
        let declaration = member(named(root, 0));
        let type_node = field(declaration, "type");
        assert_eq!(type_node.kind(), "primitive_type");
        assert_eq!(text(source, type_node), "int");
        let modifier = only_direct(declaration, "ms_call_modifier");
        assert_eq!(text(source, modifier), "STDMETHODCALLTYPE");
        let function = only_direct(declaration, "function_declarator");
        let name = field(function, "declarator");
        assert_eq!(name.kind(), "field_identifier");
        assert_eq!(text(source, name), "f");
        let parameters = field(function, "parameters");
        assert_eq!(parameters.named_child_count(), 1);
        let parameter = named(parameters, 0);
        assert_eq!(parameter.kind(), "parameter_declaration");
        let parameter_type = field(parameter, "type");
        assert_eq!(parameter_type.kind(), "primitive_type");
        assert_eq!(text(source, parameter_type), "int");
        let parameter_name = field(parameter, "declarator");
        assert_eq!(parameter_name.kind(), "identifier");
        assert_eq!(text(source, parameter_name), "n");
    }
}

#[test]
fn calling_convention_macro_is_not_the_function_name() {
    let source = concat!(
        "#define LIB_CALL\n",
        "struct Foo { static void LIB_CALL dispatch(int* /*ctx*/, int* value) noexcept {} };\n",
        "void LIB_CALL release(int* ctx, int* q) noexcept {}\n",
    );
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    assert!(
        !root.has_error(),
        "must parse clean, sexp: {}",
        root.to_sexp()
    );
    let mut cursor = root.walk();
    let struct_specifier = root
        .named_children(&mut cursor)
        .find(|child| child.kind() == "struct_specifier")
        .expect("struct specifier");
    let body = struct_specifier.child_by_field_name("body").expect("body");
    let member = body.named_child(0).expect("member definition");
    let mut cursor = root.walk();
    let free = root
        .named_children(&mut cursor)
        .find(|child| child.kind() == "function_definition")
        .expect("free definition");
    let cases = [
        (member, "dispatch", [None, Some("value")]),
        (free, "release", [Some("ctx"), Some("q")]),
    ];
    for (definition, name, expected) in cases {
        assert_eq!(definition.kind(), "function_definition");
        let function = definition
            .child_by_field_name("declarator")
            .expect("declarator");
        assert_eq!(function.kind(), "function_declarator");
        let name_node = function.child_by_field_name("declarator").expect("name");
        assert_eq!(&source[name_node.byte_range()], name);
        let list = function
            .child_by_field_name("parameters")
            .expect("parameters");
        assert_eq!(list.kind(), "parameter_list");
        let mut cursor = list.walk();
        let mut parameters = list
            .named_children(&mut cursor)
            .filter(|parameter| parameter.kind() != "comment");
        for expected_parameter in expected {
            let parameter = parameters.next().expect("parameter");
            let declarator = parameter
                .child_by_field_name("declarator")
                .expect("declarator");
            match expected_parameter {
                Some(parameter_name) => {
                    assert_eq!(declarator.kind(), "pointer_declarator");
                    let inner = declarator.child_by_field_name("declarator").expect("inner");
                    assert_eq!(&source[inner.byte_range()], parameter_name);
                }
                None => assert_eq!(declarator.kind(), "abstract_pointer_declarator"),
            }
        }
        assert!(parameters.next().is_none(), "unexpected extra parameter");
        let mut cursor = function.walk();
        let mut noexcept = function
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "noexcept");
        assert_eq!(
            &source[noexcept.next().expect("noexcept").byte_range()],
            "noexcept"
        );
        assert!(noexcept.next().is_none(), "function must own one noexcept");
    }
}

#[test]
fn bare_lib_call_free_prototype_has_function_declarator() {
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    for (return_type, return_kind) in [
        ("void", Some("primitive_type")),
        ("int", Some("primitive_type")),
        ("Key", Some("type_identifier")),
        ("auto", None),
    ] {
        let trailing = if return_type == "auto" { " -> int" } else { "" };
        let source = format!(
            "#define LIB_CALL\nusing Key = int;\n{return_type} LIB_CALL f(Key){trailing};\n"
        );
        let tree = parser.parse(&source, None).expect("parser returns a tree");
        let root = tree.root_node();
        assert!(
            !root.has_error() && !root.to_sexp().contains("MISSING"),
            "free prototype must parse clean, sexp: {}",
            root.to_sexp()
        );
        let mut cursor = root.walk();
        let mut declarations = root
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "declaration");
        let declaration = declarations.next().expect("declaration");
        assert!(
            declarations.next().is_none(),
            "unexpected extra declaration"
        );
        let type_node = declaration.child_by_field_name("type").expect("type");
        if let Some(return_kind) = return_kind {
            assert_eq!(type_node.kind(), return_kind, "sexp: {}", root.to_sexp());
        }
        assert_eq!(&source[type_node.byte_range()], return_type);
        let mut cursor = declaration.walk();
        let mut declarators = declaration.children_by_field_name("declarator", &mut cursor);
        let declarator = declarators.next().expect("declarator");
        assert!(declarators.next().is_none(), "unexpected extra declarator");
        assert_eq!(
            declarator.kind(),
            "function_declarator",
            "sexp: {}",
            root.to_sexp()
        );
        let name_node = declarator.child_by_field_name("declarator").expect("name");
        assert_eq!(&source[name_node.byte_range()], "f");
        let mut cursor = declaration.walk();
        let mut qualifiers = declaration
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "macro_qualifier");
        let qualifier = qualifiers.next().expect("macro_qualifier");
        assert_eq!(&source[qualifier.byte_range()], "LIB_CALL");
        assert!(
            qualifiers.next().is_none(),
            "macro_qualifier must appear once"
        );
    }
}

#[test]
fn calling_convention_macro_is_not_a_prototype_declarator() {
    let source = concat!(
        "#define CC\n",
        "void CC solo(int) noexcept;\n",
        "void CC foo(int) noexcept, CC bar(double) noexcept;\n",
    );
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    assert!(
        !root.has_error(),
        "must parse clean, sexp: {}",
        root.to_sexp()
    );
    let mut cursor = root.walk();
    let mut declarations = root
        .named_children(&mut cursor)
        .filter(|child| child.kind() == "declaration");
    let first_declaration = declarations.next().expect("first declaration");
    let mut cursor = first_declaration.walk();
    let mut declarators = first_declaration.children_by_field_name("declarator", &mut cursor);
    let expected_name = "solo";
    let declarator = declarators.next().expect("declarator");
    assert_eq!(
        declarator.kind(),
        "function_declarator",
        "sexp: {}",
        root.to_sexp()
    );
    let name_node = declarator.child_by_field_name("declarator").expect("name");
    assert_eq!(&source[name_node.byte_range()], expected_name);
    assert!(
        declarators.next().is_none(),
        "unexpected extra declarator, sexp: {}",
        root.to_sexp()
    );
    let second_declaration = declarations.next().expect("second declaration");
    let mut cursor = second_declaration.walk();
    let mut declarators = second_declaration.children_by_field_name("declarator", &mut cursor);
    for expected_name in ["foo", "bar"] {
        let declarator = declarators.next().expect("declarator");
        assert_eq!(
            declarator.kind(),
            "function_declarator",
            "sexp: {}",
            root.to_sexp()
        );
        let name_node = declarator.child_by_field_name("declarator").expect("name");
        assert_eq!(&source[name_node.byte_range()], expected_name);
    }
    assert!(
        declarators.next().is_none(),
        "unexpected extra declarator, sexp: {}",
        root.to_sexp()
    );
    assert!(
        declarations.next().is_none(),
        "unexpected extra declaration, sexp: {}",
        root.to_sexp()
    );
}

#[test]
fn long_bare_lib_call_member_prototype_keeps_long_method_name() {
    let convention = format!("{}_CALL", "A".repeat(130));
    let method = "a".repeat(166);
    let gap = " ".repeat(261);
    let source = format!(
        "#define {convention}\nusing Key=int;\nstruct S {{ int {convention} {method}{gap}(Key); }};\n"
    );
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    let tree = parser.parse(&source, None).expect("parser returns a tree");
    let root = tree.root_node();
    assert!(!root.has_error());
    let struct_specifier = root.named_child(2u32).expect("struct specifier");
    assert_eq!(struct_specifier.kind(), "struct_specifier");
    let body = struct_specifier.child_by_field_name("body").expect("body");
    let field_declaration = body.named_child(0u32).expect("field declaration");
    assert_eq!(field_declaration.kind(), "field_declaration");
    let declarator = field_declaration
        .child_by_field_name("declarator")
        .expect("declarator");
    assert_eq!(declarator.kind(), "function_declarator");
    let name_node = declarator.child_by_field_name("declarator").expect("name");
    assert_eq!(name_node.kind(), "field_identifier");
    assert_eq!(&source[name_node.byte_range()], method.as_str());
    let qualifier = field_declaration
        .named_child(1u32)
        .expect("macro_qualifier");
    assert_eq!(qualifier.kind(), "macro_qualifier");
    assert_eq!(&source[qualifier.byte_range()], convention.as_str());
}

#[test]
fn bare_lib_call_member_prototype_has_function_declarator() {
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    for (prefix, return_type, return_kind, parameter_type, parameter_type_kind) in [
        ("", "void", "primitive_type", "int", "primitive_type"),
        (
            "using Key = int;\n",
            "void",
            "primitive_type",
            "Key",
            "type_identifier",
        ),
        (
            "using Key = int;\n",
            "int",
            "primitive_type",
            "Key",
            "type_identifier",
        ),
        (
            "using Key = int;\n",
            "Key",
            "type_identifier",
            "Key",
            "type_identifier",
        ),
    ] {
        let source = format!(
            "#define LIB_CALL\n{prefix}struct S {{ {return_type} LIB_CALL f({parameter_type}); }};\n"
        );
        let tree = parser.parse(&source, None).expect("parser returns a tree");
        let root = tree.root_node();
        assert!(!root.has_error(), "sexp: {}", root.to_sexp());
        let mut cursor = root.walk();
        let struct_specifier = root
            .named_children(&mut cursor)
            .find(|child| child.kind() == "struct_specifier")
            .expect("struct specifier");
        let body = struct_specifier.child_by_field_name("body").expect("body");
        let field_declaration = body.named_child(0).expect("field declaration");
        assert_eq!(field_declaration.kind(), "field_declaration");
        assert_eq!(body.named_child_count(), 1);
        let return_type_node = field_declaration
            .child_by_field_name("type")
            .expect("return type");
        assert_eq!(return_type_node.kind(), return_kind);
        assert_eq!(&source[return_type_node.byte_range()], return_type);
        let mut cursor = field_declaration.walk();
        let mut declarators = field_declaration.children_by_field_name("declarator", &mut cursor);
        let declarator = declarators.next().expect("declarator");
        assert!(declarators.next().is_none());
        assert_eq!(declarator.kind(), "function_declarator");
        let name_node = declarator
            .child_by_field_name("declarator")
            .expect("inner declarator");
        assert_eq!(&source[name_node.byte_range()], "f");
        let mut cursor = field_declaration.walk();
        let mut qualifiers = field_declaration
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "macro_qualifier");
        let qualifier = qualifiers.next().expect("macro_qualifier");
        assert_eq!(&source[qualifier.byte_range()], "LIB_CALL");
        assert!(qualifiers.next().is_none());
        let parameters = declarator
            .child_by_field_name("parameters")
            .expect("parameters");
        assert_eq!(parameters.kind(), "parameter_list");
        let parameter = parameters.named_child(0).expect("parameter");
        assert_eq!(parameter.kind(), "parameter_declaration");
        assert_eq!(parameters.named_child_count(), 1);
        let type_node = parameter.child_by_field_name("type").expect("type");
        assert_eq!(type_node.kind(), parameter_type_kind);
        assert_eq!(&source[type_node.byte_range()], parameter_type);
    }
    let source = "struct S { int counter UNKNOWN_ANNOTATION(mutex); };\n";
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    if !root.has_error() {
        let mut cursor = root.walk();
        let struct_specifier = root
            .named_children(&mut cursor)
            .find(|child| child.kind() == "struct_specifier")
            .expect("struct specifier");
        let body = struct_specifier.child_by_field_name("body").expect("body");
        let mut cursor = body.walk();
        for member in body.named_children(&mut cursor) {
            assert_ne!(member.kind(), "function_definition");
            let mut declarator_cursor = member.walk();
            for declarator in member.children_by_field_name("declarator", &mut declarator_cursor) {
                assert_ne!(declarator.kind(), "function_declarator");
            }
        }
    }
    let source = "void f(int);\n";
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    assert!(!root.has_error());
    let mut cursor = root.walk();
    let declaration = root
        .named_children(&mut cursor)
        .find(|child| child.kind() == "declaration")
        .expect("declaration");
    let type_node = declaration.child_by_field_name("type").expect("type");
    assert_eq!(type_node.kind(), "primitive_type");
    assert_eq!(&source[type_node.byte_range()], "void");
    assert_eq!(type_node.child_count(), 0);
}

#[test]
fn comma_lib_call_member_prototypes_keep_both_function_declarators() {
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    for (declaration, return_type) in [
        ("void LIB_CALL work(Key), other(Key);", "void"),
        ("void work(Key), LIB_CALL other(Key);", "void"),
        ("void LIB_CALL work(Key), LIB_CALL other(Key);", "void"),
        (
            "static void LIB_CALL work(Key), LIB_CALL other(Key);",
            "void",
        ),
        ("int LIB_CALL work(Key), LIB_CALL other(Key);", "int"),
    ] {
        let source = format!("#define LIB_CALL\nusing Key = int;\nstruct S {{ {declaration} }};\n");
        let tree = parser.parse(&source, None).expect("parser returns a tree");
        let root = tree.root_node();
        assert!(!root.has_error());
        let mut cursor = root.walk();
        let body = root
            .named_children(&mut cursor)
            .find(|child| child.kind() == "struct_specifier")
            .expect("struct specifier")
            .child_by_field_name("body")
            .expect("body");
        let mut cursor = body.walk();
        let mut members = body.named_children(&mut cursor);
        let field_declaration = members.next().expect("field declaration");
        assert_eq!(field_declaration.kind(), "field_declaration");
        assert!(members.next().is_none());
        let type_node = field_declaration.child_by_field_name("type").expect("type");
        assert_eq!(&source[type_node.byte_range()], return_type);
        let mut cursor = field_declaration.walk();
        let mut declarators = field_declaration.children_by_field_name("declarator", &mut cursor);
        for expected_name in ["work", "other"] {
            let declarator = declarators.next().expect("declarator");
            assert_eq!(declarator.kind(), "function_declarator");
            let name = declarator.child_by_field_name("declarator").expect("name");
            assert_eq!(&source[name.byte_range()], expected_name);
            let parameters = declarator
                .child_by_field_name("parameters")
                .expect("parameters");
            let mut cursor = parameters.walk();
            let mut named_parameters = parameters.named_children(&mut cursor);
            let parameter = named_parameters.next().expect("parameter");
            assert_eq!(parameter.kind(), "parameter_declaration");
            assert!(named_parameters.next().is_none());
            let parameter_type = parameter.child_by_field_name("type").expect("type");
            assert_eq!(&source[parameter_type.byte_range()], "Key");
        }
        assert!(declarators.next().is_none());
    }
}

#[test]
fn missing_semicolon_before_namespace_is_not_swallowed_as_function() {
    fn has_top_level(root: tree_sitter::Node<'_>, kind: &str) -> bool {
        let mut cursor = root.walk();
        root.named_children(&mut cursor)
            .any(|child| child.kind() == kind)
    }
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    for source in [
        "class Reader {} namespace Lib { void f(){} }",
        "struct Reader {} namespace { int f(); }",
    ] {
        let tree = parser.parse(source, None).expect("parser returns a tree");
        assert!(
            tree.root_node().has_error(),
            "missing semicolon before namespace must be rejected: {source}"
        );
    }
    for (source, class_kind) in [
        (
            "class Reader {}; namespace Lib { void f(){} }",
            "class_specifier",
        ),
        (
            "struct Reader {}; namespace { int f(); }",
            "struct_specifier",
        ),
    ] {
        let tree = parser.parse(source, None).expect("parser returns a tree");
        let root = tree.root_node();
        assert!(
            !root.has_error(),
            "semicolon variant must parse clean: {source}"
        );
        assert!(
            has_top_level(root, class_kind),
            "semicolon variant must keep a top-level {class_kind}: {source}"
        );
        assert!(
            has_top_level(root, "namespace_definition"),
            "semicolon variant must keep a top-level namespace_definition: {source}"
        );
        assert!(
            !has_top_level(root, "function_definition"),
            "namespace must not be swallowed by a top-level function_definition: {source}"
        );
    }
    for source in [
        "struct S {} instance;",
        concat!("#define namespace ALIAS\n", "int ALIAS;"),
    ] {
        let tree = parser.parse(source, None).expect("parser returns a tree");
        assert!(
            !tree.root_node().has_error(),
            "control must parse clean: {source}"
        );
    }
}

#[test]
fn lib_call_comment_gaps_keep_pointer_method() {
    fn collect_comments<'tree>(
        node: tree_sitter::Node<'tree>,
        comments: &mut Vec<tree_sitter::Node<'tree>>,
    ) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if child.kind() == "comment" {
                comments.push(child);
            } else {
                collect_comments(child, comments);
            }
        }
    }
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    for (source, expected_comments) in [
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL /*c*/ work(Key); };\n",
            ),
            &["/*c*/"][..],
        ),
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL/**/work/**/(Key); };\n",
            ),
            &["/**/", "/**/"][..],
        ),
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL //c\n",
                "work//c\n",
                "(Key); };\n",
            ),
            &["//c", "//c"][..],
        ),
    ] {
        let tree = parser.parse(source, None).expect("parser returns a tree");
        let root = tree.root_node();
        assert!(
            !root.has_error() && !root.to_sexp().contains("MISSING"),
            "sexp: {}",
            root.to_sexp()
        );
        let mut cursor = root.walk();
        let struct_specifier = root
            .named_children(&mut cursor)
            .find(|child| child.kind() == "struct_specifier")
            .expect("struct specifier");
        let body = struct_specifier.child_by_field_name("body").expect("body");
        assert_eq!(body.named_child_count(), 1, "sexp: {}", root.to_sexp());
        let field_declaration = body.named_child(0u32).expect("field declaration");
        assert_eq!(field_declaration.kind(), "field_declaration");
        let type_node = field_declaration.child_by_field_name("type").expect("type");
        assert_eq!(&source[type_node.byte_range()], "void");
        let pointer_declarator = field_declaration
            .child_by_field_name("declarator")
            .expect("declarator");
        assert_eq!(
            pointer_declarator.kind(),
            "pointer_declarator",
            "sexp: {}",
            root.to_sexp()
        );
        let function_declarator = pointer_declarator
            .child_by_field_name("declarator")
            .expect("function declarator");
        assert_eq!(function_declarator.kind(), "function_declarator");
        let name_node = function_declarator
            .child_by_field_name("declarator")
            .expect("name");
        assert_eq!(name_node.kind(), "field_identifier");
        assert_eq!(&source[name_node.byte_range()], "work");
        let parameters = function_declarator
            .child_by_field_name("parameters")
            .expect("parameters");
        let parameter = parameters.named_child(0u32).expect("parameter");
        assert_eq!(parameter.kind(), "parameter_declaration");
        let parameter_type = parameter.child_by_field_name("type").expect("type");
        assert_eq!(&source[parameter_type.byte_range()], "Key");
        let mut cursor = pointer_declarator.walk();
        let mut qualifiers = pointer_declarator
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "macro_qualifier");
        let qualifier = qualifiers.next().expect("macro_qualifier");
        assert!(qualifiers.next().is_none(), "sexp: {}", root.to_sexp());
        assert_eq!(&source[qualifier.byte_range()], "LIB_CALL");
        let mut comments = Vec::new();
        collect_comments(root, &mut comments);
        assert_eq!(
            comments.len(),
            expected_comments.len(),
            "sexp: {}",
            root.to_sexp()
        );
        for (comment, expected) in comments.iter().zip(expected_comments.iter()) {
            assert_eq!(&source[comment.byte_range()], *expected);
        }
        let mut previous_end = 0usize;
        for comment in &comments {
            assert!(comment.start_byte() >= previous_end);
            previous_end = comment.end_byte();
        }
        assert!(qualifier.end_byte() <= comments[0].start_byte());
    }
    let source = concat!(
        "#define LIB_CALL\n",
        "using Key = int;\n",
        "struct S { void *LIB_CALL /*c work(Key); };\n",
    );
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    assert!(
        root.has_error(),
        "unclosed comment must be rejected, sexp: {}",
        root.to_sexp()
    );
}

#[test]
fn method_prefix_line_splices_unicode_and_operator_declarators_parse() {
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    for (source, expected) in [
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL //c\\\n",
                "ignored;\n",
                "work(Key); };\n",
            ),
            "work",
        ),
        (
            concat!(
                "#define LIB_CALL\r\n",
                "using Key = int;\r\n",
                "struct S { void *LIB_CALL //c\\\r\n",
                "ignored;\r\n",
                "work(Key); };\r\n",
            ),
            "work",
        ),
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL ŇUARDED_BY(Key); };\n",
            ),
            "ŇUARDED_BY",
        ),
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL operator+(int); };\n",
            ),
            "operator+",
        ),
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL //c\\ \n",
                "ignored;\n",
                "work(Key); };\n",
            ),
            "work",
        ),
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL \\\n",
                "work(Key); };\n",
            ),
            "work",
        ),
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL work\\\n",
                "(Key); };\n",
            ),
            "work",
        ),
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL \\u00E9(Key); };\n",
            ),
            "\\u00E9",
        ),
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL operator()(int); };\n",
            ),
            "operator()",
        ),
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *operator+(int); };\n",
                "void *LIB_CALL S::operator+(int) { return nullptr; }\n",
            ),
            "operator+",
        ),
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL operator/(int); };\n",
            ),
            "operator/",
        ),
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL operator/=(int); };\n",
            ),
            "operator/=",
        ),
        (
            concat!(
                "#define LIB_CALL\n",
                "using Key = int;\n",
                "struct S { void *LIB_CALL operator\\\n",
                "+(int); };\n",
            ),
            "operator+",
        ),
    ] {
        let tree = parser.parse(source, None).expect("parser returns a tree");
        let root = tree.root_node();
        assert!(
            !root.has_error() && !root.to_sexp().contains("MISSING"),
            "sexp: {}",
            root.to_sexp()
        );
        let mut stack = vec![root];
        let mut found = false;
        while let Some(node) = stack.pop() {
            let text = source[node.byte_range()]
                .replace("\\\r\n", "")
                .replace("\\\n", "");
            if text == expected {
                found = true;
                break;
            }
            stack.extend((0..node.child_count()).filter_map(|i| node.child(i)));
        }
        assert!(found, "expected {expected:?} in sexp: {}", root.to_sexp());
    }
}
