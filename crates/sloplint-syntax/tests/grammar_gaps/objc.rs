//! Valid Objective-C that the pinned tree-sitter-objc 3.0.2 grammar rejects.
//!
//! Every repro here ships in AFNetworking or SDWebImage headers, which are
//! plain non-preprocessed sources: `NS_ENUM`/`NS_OPTIONS`/`NS_ERROR_ENUM`
//! typedefs, trailing `NS_STRING_ENUM`-family annotations, bare
//! `NS_ASSUME_NONNULL_BEGIN`/`END` and `NS_SWIFT_*` annotations, stacked and
//! mid-enumerator availability attributes, `__has_warning` with a string
//! operand, `__has_include` with an angle-bracket operand,
//! and the `NS_ENUM`/`NS_OPTIONS` fallback `#define`s. Both `#ifdef` and
//! `#if defined(...)` preserve guarded properties and method definitions.
//! The guard tests pin inputs that already parsed (a lone trailing
//! availability attribute, the `NS_ENUM` fallback defines, forward
//! declarations, generics), and the control tests pin inputs that stay
//! errors, so the grammar cannot drift toward accepting
//! invalid code or regress existing behavior. The control tests read facts
//! from the parsed tree, so a node-shape regression shows up as a changed
//! fact and not only as a new error.

use std::sync::LazyLock;

use sloplint_core::facts::ArgShape;
use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run(source: &str) -> Analysis<'_> {
    let input = FileInput {
        lang: Lang::ObjC,
        path: "gap.m",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

fn run_clean(source: &str) -> Analysis<'_> {
    // Raw-tree verdict first: recovery can insert MISSING nodes that are invisible to
    // cursor walks, so an `analyze`-only check would pass them as clean (false green).
    // An error-to-hidden-MISSING swap is not a fix.
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_objc::LANGUAGE.into())
        .expect("objc language loads");
    let tree = parser.parse(source, None).expect("source parses to a tree");
    assert!(
        !tree.root_node().has_error(),
        "valid ObjC must parse cleanly on the raw tree in:\n{source}"
    );
    assert!(
        !tree.root_node().to_sexp().contains("MISSING"),
        "valid ObjC raw tree must not hide recovery nodes in:\n{source}"
    );
    let analysis = run(source);
    assert!(
        analysis.parse_error.is_none(),
        "valid ObjC must parse cleanly, first error at {:?} in:\n{source}",
        analysis.parse_error
    );
    analysis
}

fn function_names<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.functions.iter().map(|f| f.name).collect()
}

fn type_names<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.types.iter().map(|t| t.name).collect()
}

#[test]
fn selector_arity_must_hold_on_every_route_to_the_call() {
    let declaration = "#define Invoke(a, name) (a)\n";
    let call = "int f(int a) { return Invoke(a, copy:); }";
    for header in [
        format!("#if FAST\n{declaration}#else\n{declaration}#endif\n"),
        format!("{declaration}#if FAST\n{declaration}#endif\n"),
        format!(
            "#if FAST\n{declaration}#elif OTHER\n#define Invoke(a, name, ...) a\n#else\n{declaration}#endif\n"
        ),
        format!(
            "#if OUTER\n#if INNER\n{declaration}#else\n{declaration}#endif\n#else\n{declaration}#endif\n"
        ),
    ] {
        let source = format!("{header}{call}");
        let analysis = run_clean(&source);
        let [invocation] = analysis.facts.calls.as_slice() else {
            panic!("one invocation")
        };
        assert_eq!((invocation.callee, invocation.args.len()), ("Invoke", 2));
    }
    for header in [
        format!("#if FAST\n{declaration}#else\n#define Invoke(a) a\n#endif\n"),
        format!("{declaration}#if FAST\n#undef Invoke\n#endif\n"),
        format!("#if FAST\n{declaration}#elif SLOW\n{declaration}#endif\n"),
    ] {
        let source = format!("{header}{call}");
        let rejected = run(&source);
        assert!(
            rejected.parse_error.is_some() && !rejected.timed_out,
            "{source}"
        );
    }
}

#[test]
fn a_macro_defined_inside_a_function_is_visible_from_its_directive() {
    let source = "@interface Adapter\n- (int)copy:(Adapter*)a;\n@end\nint f(Adapter *a) {\n#define Invoke(object, name) [object name object]\nreturn Invoke(a, copy:); }\nint g(Adapter *a) { return Invoke(a, copy:); }";
    let analysis = run_clean(source);
    let calls: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .map(|v| (v.callee, v.args.len()))
        .collect();
    assert_eq!(calls, [("Invoke", 2), ("Invoke", 2)]);
}

#[test]
fn inactive_directives_cannot_define_or_cancel_a_selector_macro() {
    let declaration = "#define Choose(a,name) (a)\n";
    let call = "int f(void) { return Choose(1, len:); }";
    for header in [
        format!("{declaration}#if 0\n#undef Choose\n#endif\n"),
        format!("#if 0\n#undef Choose\n#else\n{declaration}#endif\n"),
    ] {
        let source = format!("{header}{call}");
        let analysis = run_clean(&source);
        assert_eq!(analysis.facts.calls[0].callee, "Choose");
    }
    for header in [
        format!("#if 0\n{declaration}#endif\n"),
        format!("{declaration}#if 1\n#undef Choose\n#endif\n"),
    ] {
        let source = format!("{header}int Choose(int,int); {call}");
        assert!(run(&source).parse_error.is_some());
    }
}

#[test]
fn selector_calls_count_argument_slots_not_qualifiers_or_variadic_names() {
    for (params, first) in [
        ("a, name, args...", "a"),
        ("a, name", "const a"),
        ("a, name, ...", "a"),
    ] {
        let source = format!(
            "#define Invoke({params}) 1\nint f(int a) {{ return Invoke({first}, copy:); }}"
        );
        let analysis = run_clean(&source);
        assert_eq!(analysis.facts.calls[0].args.len(), 2);
    }
}

#[test]
fn objective_c_header_errors_point_to_the_invalid_selector() {
    let source = "@interface A\n- (int)copy:(int)a;\n@end\nint Invoke(int,int);\nint f(int a){int copy=1;return Invoke(a,copy:);}";
    let header = analyze(
        &mut Parsers::new(),
        &FileInput {
            lang: Lang::C,
            path: "api.h",
            source,
            role: CodeRole::Library,
        },
        &NO_CUSTOM,
    );
    let direct = run(source);
    let error = direct
        .parse_error
        .expect("ordinary call cannot accept a selector");
    assert_eq!(error.line, 5);
    assert_eq!(header.parse_error, Some(error));
    assert!(!header.partial && !header.timed_out && header.facts.calls.is_empty());
}

#[test]
fn selector_fragments_are_single_arguments_of_visible_macros() {
    for (params, arguments, selector) in [
        ("object, name", "a, copy:", 1),
        ("name, object", "copy:, a", 0),
        ("object, name, other", "a, copy:, a", 1),
    ] {
        let source = format!(
            "#define Invoke({params}) [object name object]\n@interface A\n- (int)copy:(A*)a;\n@end\nint f(A*a) {{ return Invoke({arguments}); }}\n"
        );
        let analysis = run_clean(&source);
        assert_eq!(function_names(&analysis), ["f"]);
        let [call] = analysis.facts.calls.as_slice() else {
            panic!("one macro invocation")
        };
        assert_eq!(call.callee, "Invoke");
        assert_eq!(call.args.len(), params.split(',').count());
        assert!(matches!(call.args[selector].shape, ArgShape::Other));
    }
    let declaration = "#define Invoke(a, name) [a name a]\n";
    let call = "int Invoke(int, int); int f(int a) { int copy = 1; return Invoke(a, copy:); }\n";
    for source in [
        call.to_owned(),
        format!("{call}{declaration}"),
        format!("{declaration}#undef Invoke /* end */\n{call}"),
        format!("#if FAST\n{declaration}#endif\n{call}"),
        format!(
            "{declaration}int f(int a) {{\n#undef Invoke\nint Invoke(int,int); int copy=1; return Invoke(a,copy:); }}\n"
        ),
        format!("{declaration}int f(int a) {{ return Invoke(a,copy:,a); }}\n"),
    ] {
        let analysis = run(&source);
        assert!(
            analysis.parse_error.is_some() && !analysis.timed_out,
            "{source}"
        );
    }
}

#[test]
fn guarded_ivar_blocks_and_fields_keep_the_following_method() {
    for definition in [
        "#if FEATURE\n{ int value; }\n#endif\n",
        "{ int value;\n#if FEATURE\nlong extra;\n#endif\n}\n",
    ] {
        let source = format!(
            "@interface Box\n@end\n@implementation Box\n{definition}- (int)read {{ return 1; }}\n@end\n"
        );
        let analysis = run_clean(&source);
        assert_eq!(function_names(&analysis), ["read"]);
        assert!(analysis.facts.ambient.is_empty());
        let broken = source.replace("#endif", "");
        let rejected = run(&broken);
        assert!(!rejected.timed_out && rejected.parse_error.is_some());
    }
}

#[test]
fn dictionary_arms_preserve_values_and_require_separators() {
    let header = concat!(
        "typedef unsigned long NSUInteger;\n@interface NSDictionary\n",
        "+ (id)dictionaryWithObjects:(const id [])o forKeys:(const id [])k count:(NSUInteger)c;\n",
        "@end\nid extra(id);\nid table(id a, id b) { return @{\n",
    );
    for entries in [
        "a:b,\n#if FLAG\nb:extra(a),\n#endif\na:b",
        "a:b,\n#if FLAG\nb:extra(a)\n#endif",
        "a:b,\n#ifdef FLAG\nb:extra(a)\n#endif",
        "#if FLAG\na:extra(b)\n#else\nb:a\n#endif",
    ] {
        let source = format!("{header}{entries}\n}}; }}\n");
        let analysis = run_clean(&source);
        assert_eq!(function_names(&analysis), ["table"]);
        let [call] = analysis.facts.calls.as_slice() else {
            panic!("expected only the call inside the value");
        };
        assert_eq!(call.callee, "extra");
    }
    for entries in ["a:b\n#if FLAG\nb:a,\n#endif\na:b", "a:b,\n#if FLAG\nb:a,"] {
        let source = format!("{header}{entries}\n}}; }}\n");
        let rejected = run(&source);
        assert!(!rejected.timed_out && rejected.parse_error.is_some());
    }
}

#[test]
fn conditional_parameters_can_hide_the_thread_class() {
    let source = concat!(
        "@interface NSThread\n+ (void)sleepUntilDate:(id)date;\n@end\n",
        "void example(id d\n#ifdef FLAG\n, NSThread *NSThread\n#endif\n) {\n",
        "[NSThread sleepUntilDate:d]; }\n",
        "void work(id d) { void (^b)(int\n#ifdef FLAG\n, NSThread *\n#endif\n) = ",
        "^(int a\n#ifdef FLAG\n, NSThread *NSThread\n#endif\n) { [NSThread sleepUntilDate:d]; };\n",
        "[NSThread sleepUntilDate:d]; }\n",
    );
    let analysis = run_clean(source);
    let [sleep] = analysis.facts.blocking_sleeps.as_slice() else {
        panic!("only the class message outside the block is a blocking sleep");
    };
    assert_eq!(
        sleep.byte as usize,
        source.rfind("[NSThread").expect("class message")
    );
    let distinct = source.replace("*NSThread", "*thread");
    assert_eq!(run_clean(&distinct).facts.blocking_sleeps.len(), 3);
}

#[test]
fn optional_static_on_a_prototype_rules_out_an_unconditional_public_api() {
    let analysis = run_clean(
        "#if FLAG\nstatic\n#else\nextern\n#endif\nint send(int);\nint send(int x){return x;}\n",
    );
    assert_eq!(function_names(&analysis), ["send"]);
    assert!(!analysis.facts.functions[0].exported());
}

#[test]
fn block_qualifiers_are_not_parameter_names() {
    let analysis = run_clean(concat!(
        "#define NS_NOESCAPE __attribute__((noescape))\n",
        "int apply(int (^work)(int) NS_NOESCAPE, int n) { return work(n); }\n",
        "@interface Store\n-(void)send:(int (^)(void))op;\n@end\n",
        "@implementation Store\n- (void)send:(int (^NS_NOESCAPE)(void))op { op(); }\n@end\n",
    ));
    assert_eq!(function_names(&analysis), ["apply", "send"]);
    assert_eq!(analysis.facts.functions[0].params[0].name, "work");
    assert_eq!(analysis.facts.functions[1].params[0].name, "op");
    assert_eq!(
        analysis
            .facts
            .calls
            .iter()
            .map(|call| call.callee)
            .collect::<Vec<_>>(),
        ["work", "op"]
    );
}

#[test]
fn concatenated_receivers_stop_before_the_selector() {
    let declaration =
        "@interface NSString\n- (int)length;\n- (int)dataUsingEncoding:(int)enc;\n@end\n";
    for (message, selector, arity) in [
        (r#"@"a" @"b" length"#, "length", 0),
        (r#"@"a" "b" length"#, "length", 0),
        ("@\"a\"\n@\"b\" dataUsingEncoding:4", "dataUsingEncoding", 1),
    ] {
        let source = format!("{declaration}int f(void) {{ return [{message}]; }}\n");
        let analysis = run_clean(&source);
        let [call] = analysis.facts.calls.as_slice() else {
            panic!("expected one message send: {message}");
        };
        assert_eq!(call.callee, selector);
        assert_eq!(call.args.len(), arity);
    }
    for missing in ["", "dataUsingEncoding:"] {
        let source = format!("{declaration}int f(void) {{ return [@\"a\" @\"b\" {missing}]; }}\n");
        let analysis = run(&source);
        assert!(
            !analysis.timed_out && analysis.parse_error.is_some(),
            "{source}"
        );
    }
}

#[test]
fn ns_enum_typedef_parses() {
    let source = concat!(
        "typedef NS_ENUM(NSUInteger, SDCallbackPolicy) {\n",
        "    SDCallbackPolicyFireAndForget = 0,\n",
        "    SDCallbackPolicyEnsureExecute = 1,\n",
        "};\n",
    );
    let analysis = run_clean(source);
    assert!(
        type_names(&analysis).contains(&"SDCallbackPolicy"),
        "the enum name is still a type: {:?}",
        analysis.facts.types
    );
}

#[test]
fn ns_options_typedef_parses() {
    let source = concat!(
        "typedef NS_OPTIONS(NSUInteger, SDImageCacheOptions) {\n",
        "    SDImageCacheRetryFailed = 1 << 0,\n",
        "    SDImageCacheLowPriority = 1 << 1,\n",
        "};\n",
    );
    let analysis = run_clean(source);
    assert!(
        type_names(&analysis).contains(&"SDImageCacheOptions"),
        "the options name is still a type: {:?}",
        analysis.facts.types
    );
}

#[test]
fn ns_error_enum_typedef_parses() {
    let source = concat!(
        "typedef NS_ERROR_ENUM(SDWebImageErrorDomain, SDWebImageError) {\n",
        "    SDWebImageErrorBadImageData = 0,\n",
        "};\n",
    );
    let analysis = run_clean(source);
    assert!(
        type_names(&analysis).contains(&"SDWebImageError"),
        "the error name is still a type: {:?}",
        analysis.facts.types
    );
}

#[test]
fn enumerator_with_availability_before_value_parses() {
    let source = concat!(
        "typedef NS_OPTIONS(NSUInteger, SDWebImageOptions) {\n",
        "    SDWebImageAvoidDecodeImage API_DEPRECATED(\"Use X instead\", macos(10.10, 10.10), ios(8.0, 8.0)) = 1 << 18,\n",
        "    SDWebImageScaleDownLargeImages = 1 << 20,\n",
        "};\n",
    );
    let analysis = run_clean(source);
    assert!(
        type_names(&analysis).contains(&"SDWebImageOptions"),
        "the options name is still a type: {:?}",
        analysis.facts.types
    );
}

#[test]
fn string_enum_annotations_parse() {
    let source = concat!(
        "typedef NSString * SDImageCoderOption NS_STRING_ENUM;\n",
        "typedef NSString * SDWebImageContextOption NS_EXTENSIBLE_STRING_ENUM;\n",
        "typedef NSInteger SDImageFormat NS_TYPED_EXTENSIBLE_ENUM;\n",
        "typedef NSInteger SDScalePolicy NS_TYPED_ENUM;\n",
    );
    let analysis = run_clean(source);
    for name in [
        "SDImageCoderOption",
        "SDWebImageContextOption",
        "SDImageFormat",
        "SDScalePolicy",
    ] {
        assert!(
            type_names(&analysis).contains(&name),
            "typedef `{name}` is still recorded: {:?}",
            analysis.facts.types
        );
    }
}

#[test]
fn plain_typedefs_still_parse() {
    let analysis =
        run_clean("typedef NSString * SDPlainOption;\ntypedef NSInteger SDPlainCount;\n");
    for name in ["SDPlainOption", "SDPlainCount"] {
        assert!(
            type_names(&analysis).contains(&name),
            "typedef `{name}` is still recorded: {:?}",
            analysis.facts.types
        );
    }
}

#[test]
fn assume_nonnull_region_parses() {
    let source = concat!(
        "NS_ASSUME_NONNULL_BEGIN\n",
        "\n",
        "@interface WindowController : NSWindowController\n",
        "\n",
        "@end\n",
        "\n",
        "NS_ASSUME_NONNULL_END\n",
    );
    let analysis = run_clean(source);
    assert!(
        type_names(&analysis).contains(&"WindowController"),
        "the class is still a type: {:?}",
        analysis.facts.types
    );
}

#[test]
fn assume_nonnull_end_inside_interface_parses() {
    let source = concat!(
        "@interface SDImageFramePool : NSObject\n",
        "- (void)removeAllFrames;\n",
        "NS_ASSUME_NONNULL_END\n",
        "@end\n",
    );
    // Method declarations carry no body, so the adapter records no function
    // fact for them; the class type proves the shape survived.
    let analysis = run_clean(source);
    assert!(
        type_names(&analysis).contains(&"SDImageFramePool"),
        "the class is still a type: {:?}",
        analysis.facts.types
    );
}

#[test]
fn swift_actor_annotations_parse() {
    let source = concat!(
        "NS_SWIFT_NONISOLATED\n",
        "@interface SDAnimatedImage : UIImage\n",
        "@end\n",
        "NS_SWIFT_UI_ACTOR\n",
        "@interface SDAnimatedImageView : UIImageView\n",
        "@end\n",
    );
    let analysis = run_clean(source);
    for name in ["SDAnimatedImage", "SDAnimatedImageView"] {
        assert!(
            type_names(&analysis).contains(&name),
            "the class `{name}` is still a type: {:?}",
            analysis.facts.types
        );
    }
}

#[test]
fn stacked_trailing_availability_parses() {
    let source = concat!(
        "@interface SDWebImageTransition : NSObject\n",
        "@property (nonatomic, strong, nullable) CAMediaTimingFunction *timingFunction API_UNAVAILABLE(ios, tvos, watchos) API_DEPRECATED(\"Use X instead\", macos(10.10, 10.10));\n",
        "@end\n",
    );
    run_clean(source);
}

#[test]
fn deprecated_with_replacement_on_method_parses() {
    let source = concat!(
        "@interface UIView_WebCache : NSObject\n",
        "- (void)sd_cancelCurrentImageLoad API_DEPRECATED_WITH_REPLACEMENT(\"sd_cancelLatestImageLoad\", macos(10.10, 10.10), ios(8.0, 8.0), tvos(9.0, 9.0), watchos(2.0, 2.0));\n",
        "@end\n",
    );
    // A method declaration carries no body, so no function fact is recorded;
    // parsing cleanly is the regression pin.
    run_clean(source);
}

#[test]
fn available_with_version_groups_on_property_parses() {
    let source = concat!(
        "@interface SDWebImageDownloader : NSObject\n",
        "@property (nonatomic, strong, nullable) NSURLSessionTaskMetrics *metrics API_AVAILABLE(macos(10.12), ios(10.0), watchos(3.0), tvos(10.0));\n",
        "@end\n",
    );
    run_clean(source);
}

#[test]
fn availability_annotation_before_function_pointer_typedef_parses() {
    for annotation in [
        "API_AVAILABLE(ios(13.0), tvos(13.0))\n",
        concat!(
            "API_AVAILABLE(ios(13.0), tvos(13.0))\n",
            "API_DEPRECATED(\"Use X instead\", ios(8.0))\n",
            "API_UNAVAILABLE(ios, tvos, watchos)\n",
        ),
        "API_DEPRECATED_WITH_REPLACEMENT(\"new_callback\", ios(13.0))\n",
    ] {
        let source = format!(
            "{annotation}typedef void (*Callback)(int);\nint call_callback(void) {{ return 42; }}\n"
        );
        let analysis = run_clean(&source);
        assert_eq!(function_names(&analysis), ["call_callback"], "{source}");
        assert!(type_names(&analysis).contains(&"Callback"), "{source}");
    }
    let ordinary = run_clean("API_AVAILABLE(ios(13.0)) int global;\n");
    assert!(type_names(&ordinary).is_empty());
    for broken in [
        concat!(
            "API_AVAILABLE(ios(13.0), tvos(13.0)\n",
            "typedef void (*Callback)(int);\n",
            "int call_callback(void) { return 42; }\n",
        ),
        concat!(
            "API_AVAILABLE(ios(13.0), tvos(13.0))\n",
            "typedef void (*Callback)(int)\n",
            "int call_callback(void) { return 42; }\n",
        ),
    ] {
        assert!(
            run(broken).parse_error.is_some(),
            "a broken availability annotation before a function-pointer typedef must not parse:\n{broken}"
        );
    }
}

#[test]
fn foundation_static_inline_before_extension_unavailable_parses() {
    let source = concat!(
        "FOUNDATION_STATIC_INLINE NS_EXTENSION_UNAVAILABLE(\"Unavailable in extension\")\n",
        "void load(void) { step(); }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["load"], "{source}");
    let [call] = analysis.facts.calls.as_slice() else {
        panic!("expected only the real call in:\n{source}");
    };
    assert_eq!(call.callee, "step", "{source}");

    let control_source = concat!(
        "FOUNDATION_STATIC_INLINE API_AVAILABLE(ios(13.0))\n",
        "void load(void) { step(); }\n",
    );
    let control = run_clean(control_source);
    assert_eq!(function_names(&control), ["load"], "{control_source}");
    let [call] = control.facts.calls.as_slice() else {
        panic!("expected only the real call in:\n{control_source}");
    };
    assert_eq!(call.callee, "step", "{control_source}");

    let trailing = run_clean("void load(void) API_AVAILABLE(ios(13.0)) { step(); }\n");
    assert_eq!(function_names(&trailing), ["load"]);
    assert_eq!(
        trailing
            .facts
            .calls
            .iter()
            .map(|c| c.callee)
            .collect::<Vec<_>>(),
        ["step"]
    );
    let broken = concat!(
        "FOUNDATION_STATIC_INLINE NS_EXTENSION_UNAVAILABLE(\"Unavailable in extension\"\n",
        "void load(void) { step(); }\n",
    );
    assert!(
        run(broken).parse_error.is_some(),
        "missing closing parenthesis of NS_EXTENSION_UNAVAILABLE must not parse:\n{broken}"
    );
}

#[test]
fn has_warning_with_string_operand_parses() {
    let source = concat!(
        "#if __has_warning(\"-Wunguarded-availability-new\")\n",
        "    #define AF_CAN_USE_AT_AVAILABLE 1\n",
        "#else\n",
        "    #define AF_CAN_USE_AT_AVAILABLE 0\n",
        "#endif\n",
    );
    run_clean(source);
}

#[test]
fn has_include_with_angle_and_quoted_operands_parses() {
    let source = concat!(
        "#if __has_include(<UIKit/UITraitCollection.h>) && !SD_WATCH\n",
        "#import <UIKit/UITraitCollection.h>\n",
        "#endif\n",
        "#if __has_include(\"SDWebImageCompat.h\")\n",
        "#import \"SDWebImageCompat.h\"\n",
        "#endif\n",
    );
    run_clean(source);
}

#[test]
fn ns_enum_fallback_defines_parse() {
    // SDWebImageCompat.h defines these when the SDK does not; the names are
    // keywords now, so the macro-name positions must still accept them. This
    // parsed before the patch and must keep parsing.
    let source = concat!(
        "#ifndef NS_ENUM\n",
        "#define NS_ENUM(_type, _name) enum _name : _type _name; enum _name : _type\n",
        "#endif\n",
        "#ifndef NS_OPTIONS\n",
        "#define NS_OPTIONS(_type, _name) enum _name : _type _name; enum _name : _type\n",
        "#endif\n",
    );
    run_clean(source);
}

#[test]
fn member_include_arguments_exclude_leading_space() {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_objc::LANGUAGE.into())
        .expect("objc language loads");

    for scope in ["interface", "protocol", "implementation"] {
        for (prefix, argument) in [
            ("", "\"ok.h\" "),
            ("", "\"ok.h\"   "),
            ("#define H(x) \"ok.h\"\n", "H(a.b)"),
        ] {
            let source = format!("@{scope} X\n{prefix}#include {argument}\n@end\n");
            let tree = parser
                .parse(&source, None)
                .expect("source parses to a tree");
            let start = source.find(argument).expect("include argument");
            let node = tree
                .root_node()
                .named_descendant_for_byte_range(start, start + 1)
                .expect("preprocessor argument");
            assert_eq!(node.kind(), "preproc_arg", "{source}");
            assert_eq!(&source[node.byte_range()], argument, "{source}");
        }
    }
}

#[test]
fn blanks_after_a_trailing_directive_comment_end_the_directive() {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_objc::LANGUAGE.into())
        .expect("objc language loads");

    for (open, next) in [
        ("@interface X\n", "- (void)m;\n@end\n"),
        ("@protocol X\n", "- (void)m;\n@end\n"),
        ("@implementation X\n", "- (void)m {}\n@end\n"),
        ("struct s {\n", "  int b;\n};\n"),
        ("void f(void) {\n", "  int y = 0;\n}\n"),
    ] {
        for blanks in [" ", "  ", "\t"] {
            let line = format!("#pragma mark x /* c */{blanks}\n");
            let source = format!("{open}{line}{next}");
            let tree = parser
                .parse(&source, None)
                .expect("source parses to a tree");
            assert!(!tree.root_node().has_error(), "{source:?}");
            let directive = open.len()..open.len() + line.len();
            let call = tree
                .root_node()
                .named_descendant_for_byte_range(directive.start, directive.end)
                .expect("preprocessor call");
            assert_eq!(call.kind(), "preproc_call", "{source:?}");
            assert_eq!(call.byte_range(), directive, "{source:?}");
        }
    }
}

#[test]
fn directive_items_after_a_comment_exclude_the_separator() {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_objc::LANGUAGE.into())
        .expect("objc language loads");

    for (open, close) in [
        ("", "int z;\n"),
        ("@interface X\n", "@end\n"),
        ("@protocol X\n", "@end\n"),
        ("@implementation X\n", "@end\n"),
        ("struct s {\n", "  int b;\n};\n"),
        ("void f(void) {\n", "}\n"),
    ] {
        for (line, item, kind) in [
            ("#pragma mark /* c */ x\n", "x", "preproc_arg"),
            ("#pragma mark x /* c */ /* d */\n", "/* d */", "comment"),
        ] {
            let source = format!("{open}{line}{close}");
            let tree = parser
                .parse(&source, None)
                .expect("source parses to a tree");
            assert!(!tree.root_node().has_error(), "{source:?}");
            let start = open.len() + line.rfind(item).expect("directive item");
            let node = tree
                .root_node()
                .named_descendant_for_byte_range(start, start + 1)
                .expect("directive item node");
            assert_eq!(node.kind(), kind, "{source:?}");
            assert_eq!(&source[node.byte_range()], item, "{source:?}");
        }
    }
}

#[test]
fn ifdef_around_property_preserves_the_interface() {
    let source = concat!(
        "@interface User : NSObject\n",
        "@property (readonly, nonatomic, assign) NSUInteger userID;\n",
        "#ifdef __MAC_OS_X_VERSION_MIN_REQUIRED\n",
        "@property (nonatomic, strong) NSImage *profileImage;\n",
        "#endif\n",
        "@end\n",
    );
    let analysis = run_clean(source);
    assert!(!analysis.timed_out);
    assert!(type_names(&analysis).contains(&"User"));
    run_clean(&source.replace(
        "#ifdef __MAC_OS_X_VERSION_MIN_REQUIRED",
        "#if defined(__MAC_OS_X_VERSION_MIN_REQUIRED)",
    ));
}

#[test]
fn ifdef_around_method_definition_preserves_the_method() {
    let source = concat!(
        "@implementation Foo\n",
        "#ifdef FOO\n",
        "- (void)bar {\n",
        "}\n",
        "#endif\n",
        "@end\n",
    );
    let analysis = run_clean(source);
    assert!(!analysis.timed_out);
    assert_eq!(function_names(&analysis), ["bar"]);

    let if_defined = source.replace("#ifdef FOO", "#if defined(FOO)");
    assert_eq!(function_names(&run_clean(&if_defined)), ["bar"]);
}

#[test]
fn directives_between_a_prototype_and_its_terminator_preserve_the_interface() {
    let header = run_clean(
        "@interface Logger\n- (void)send:(int)value\n#pragma mark -\n#define STREAM 1\n;\n@end\n",
    );
    assert!(type_names(&header).contains(&"Logger"));
    assert!(header.facts.functions.is_empty());
    let broken = run("@interface Logger\n- (void)send:(int)value\n#pragma mark -\n@end\n");
    assert!(broken.parse_error.is_some() && !broken.timed_out);
}

#[test]
fn directives_between_a_selector_and_body_keep_the_method_and_parameter() {
    let analysis = run_clean(concat!(
        "@implementation Logger\n",
        "- (void)flush:(int)value\n",
        "#pragma clang diagnostic push\n",
        "#define OFFSET 1\n",
        "{ writeLog(value + OFFSET); }\n",
        "- (void)close { finish(); }\n",
        "@end\n",
    ));
    assert_eq!(function_names(&analysis), ["flush", "close"]);
    assert_eq!(analysis.facts.functions[0].params[0].name, "value");
    assert_eq!(
        analysis
            .facts
            .calls
            .iter()
            .map(|c| c.callee)
            .collect::<Vec<_>>(),
        ["writeLog", "finish"]
    );
    let guarded = run_clean(
        "@implementation Logger\n#ifdef ENABLE\n- (void)flush\n#else\n- (void)flush\n#endif\n#pragma clang diagnostic push\n{ work(); }\n@end\n",
    );
    assert_eq!(function_names(&guarded), ["flush"]);
    for suffix in ["", "int next;\n{}", "- (void)next;\n{}"] {
        let source = format!(
            "@implementation Logger\n- (void)flush\n#pragma clang diagnostic push\n{suffix}\n@end\n"
        );
        let bad = run(&source);
        assert!(bad.parse_error.is_some() && !bad.timed_out, "{source}");
    }
}

#[test]
fn forward_class_and_guarded_import_still_parse() {
    // These parsed before the patch and must keep parsing.
    // A function declaration carries no body, so no function fact is
    // recorded; parsing cleanly is the regression pin. The category interface
    // and the protocol still yield their types.
    let analysis = run_clean(concat!(
        "@class AFImageDownloader;\n",
        "#if TARGET_OS_IOS || TARGET_OS_TV\n",
        "#import <UIKit/UIKit.h>\n",
        "#endif\n",
        "FOUNDATION_EXPORT NSString * AFPercentEscapedStringFromString(NSString *string);\n",
        "@interface UIProgressView (AFNetworking)\n",
        "@end\n",
        "@protocol SDImageLoader <NSObject>\n",
        "@end\n",
    ));
    assert!(
        type_names(&analysis).contains(&"SDImageLoader"),
        "the protocol is still a type: {:?}",
        analysis.facts.types
    );
}

#[test]
fn generic_class_and_protocol_id_params_still_parse() {
    // Lightweight generics and protocol-qualified `id` parsed before the
    // patch and must keep parsing.
    let source = concat!(
        "@interface MyClass<ObjectType> : NSObject\n",
        "@property (nonatomic, strong) NSArray<NSString *> *items;\n",
        "- (void)add:(NSArray<NSNumber *> *)nums;\n",
        "- (void)setLoader:(id<SDImageLoader>)loader;\n",
        "@end\n",
    );
    let analysis = run_clean(source);
    assert!(
        type_names(&analysis).contains(&"MyClass"),
        "the class is still a type: {:?}",
        analysis.facts.types
    );
}

#[test]
fn an_unterminated_interface_still_reports_a_parse_error() {
    let analysis = run("@interface Foo : NSObject\n");
    assert!(
        analysis.parse_error.is_some(),
        "a missing @end must not parse"
    );
}

#[test]
fn a_broken_method_body_still_reports_a_parse_error() {
    let analysis = run("@implementation Foo\n- (void)bar {\n@end\n");
    assert!(
        analysis.parse_error.is_some(),
        "a missing method closing brace must not parse"
    );
}

#[test]
fn a_broken_declaration_still_reports_a_parse_error() {
    let analysis = run("int x = ;\n");
    assert!(analysis.parse_error.is_some(), "`int x = ;` must not parse");
}

#[test]
fn an_ns_enum_without_its_semicolon_still_reports_a_parse_error() {
    let analysis = run("typedef NS_ENUM(NSUInteger, Foo) {\n    FooA = 0,\n}\n");
    assert!(
        analysis.parse_error.is_some(),
        "an NS_ENUM typedef without `;` must not parse"
    );
}

#[test]
fn member_macro_generators_parse_inside_interface_and_implementation() {
    // `AAPropSetFuncImplementation(T, NSString *, name)` /
    // `QMUISynthesizeBOOLProperty(...)` — whole member declarations produced
    // by a bare `NAME(args)` line, seen in AAChartKit and QMUI_iOS.
    let source = concat!(
        "@interface AAOptions : NSObject\n",
        "AAPropSetFuncDeclare(NSString *, name)\n",
        "@property (nonatomic, copy) NSString *name;\n",
        "@end\n",
        "@implementation AAOptions\n",
        "AAPropSetFuncImplementation(AAOptions, NSString *, name)\n",
        "QMUISynthesizeBOOLProperty(isOn, setOn)\n",
        "@end\n",
    );
    run_clean(source);
}

#[test]
fn attribute_macros_trailing_a_method_signature_parse() {
    // `- (void)m SPU_OBJC_DIRECT { ... }` — identifier-shaped attribute
    // macros after the selector, seen in Sparkle (`SPU_OBJC_DIRECT`) and
    // FLEX sources.
    let source = concat!(
        "@implementation Foo\n",
        "- (void)doThing SPU_OBJC_DIRECT {\n",
        "}\n",
        "- (void)other API_AVAILABLE(ios(13.0)) {\n",
        "}\n",
        "@end\n",
    );
    run_clean(source);
}

#[test]
fn bare_statement_macros_parse_inside_method_bodies() {
    // `MJRefreshCheckState`, `BeginIgnorePerformSelectorLeaksWarning` —
    // a bare identifier on its own line in statement position, seen in
    // MJRefresh and Flex.
    let source = concat!(
        "@implementation F\n",
        "- (void)refresh {\n",
        "  MJRefreshCheckState\n",
        "  [self endRefreshing];\n",
        "}\n",
        "@end\n",
    );
    run_clean(source);
}

/// `f(1)-1` and `s + sdslen(s) - 1` lexed `-1` as a signed literal —
/// the same macro_argument_list merge as C. `number_literal` is now
/// unsigned so `-`/`+` survive as binary operators.
#[test]
fn call_operand_beside_signed_number_parses() {
    let analysis = run_clean(concat!(
        "int f(int);\n",
        "int h(void) {\n",
        "  int x = f(1) - 1;\n",
        "  int y = f(1)-1;\n",
        "  int z = f(-1);\n",
        "  int w = x - 1;\n",
        "  return f(1) + 1;\n",
        "}\n",
    ));
    assert_eq!(function_names(&analysis), ["h"]);
}

/// `NAME([C class], @selector(init), __kindof C *, ^ret(args){...})` —
/// QMUI's ExtendImplementation macros pass type tokens, `@selector` and a
/// block literal as plain arguments. The `NAME(...)` read must be a
/// `macro_declaration`, not a `call_expression` that dies on `__kindof C *`.
#[test]
fn macro_arg_block_literal_and_selector_parses() {
    let analysis = run_clean(concat!(
        "void f(void) {\n",
        "  ExtendImplementationOfNonVoidMethodWithoutArguments([UIBarItem class], @selector(init), __kindof UIBarItem *, ^__kindof UIBarItem *(UIBarItem *selfObject, __kindof UIBarItem *originReturnValue) {\n",
        "    [selfObject qmui_didInitialize];\n",
        "    return originReturnValue;\n",
        "  });\n",
        "}\n",
    ));
    assert_eq!(function_names(&analysis), ["f"]);
}

/// Class-dumped headers declare clang's synthesized `.cxx_destruct`
/// selector — its name literally starts with a dot. xvim's XcodeClasses
/// headers carry one per class.
#[test]
fn dot_prefixed_method_selector_parses() {
    run_clean(concat!(
        "@interface B\n",
        "- (void).cxx_destruct;\n",
        "+ (void)shared;\n",
        "@end\n",
    ));
}

/// Anonymous enums and forward struct declarations inside `@interface`
/// ivar braces have no declarator for `struct_declaration` to claim.
#[test]
fn ivar_block_accepts_anonymous_enum_and_forward_struct() {
    run_clean(concat!(
        "@interface C {\n",
        "    enum { kMax = 100, };\n",
        "    NSMutableArray* _j;\n",
        "    struct _opaque_pthread_rwlock_t;\n",
        "}\n",
        "@end\n",
    ));
}

/// `SEL selector __unused = 0;` — a `macro_attribute` between the
/// declarator and `=` rides init_declarator's modifier repeat, the same
/// shape the C grammar accepts (xvim's Logger.m).
#[test]
fn init_declarator_with_trailing_macro_attribute_parses() {
    run_clean(concat!(
        "void f(){\n",
        "  SEL selector __unused = 0;\n",
        "}\n",
    ));
}

#[test]
fn storage_class_macro_declarations_parse() {
    let source = concat!(
        "#define DECLARE(type, name) type name\n",
        "typedef int Count;\n",
        "struct counters { DECLARE(int, count); Count (*value)(int); };\n",
        "DECLARE(int, offset) = { 0 };\n",
        "extern DECLARE(int, amount);\n",
        "static DECLARE(int, weights)[2] = {1, 2};\n",
        "const static DECLARE(int, rate) = 2;\n",
        "int get(void) { static DECLARE(int, base) = 4; return base + amount * rate; }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["get"]);
    assert!(analysis.facts.calls.is_empty());
    let broken = source.replace("= 2;", "= ;");
    assert!(
        run(&broken).parse_error.is_some(),
        "a storage-class macro declaration with an empty initializer must not parse"
    );
}

#[test]
fn in_reads_annotation_with_nested_capacity_call_parses() {
    let source = concat!(
        "#define _In_reads_(x)\n",
        "int capacity(void);\n",
        "void consume(const int *buf);\n",
        "void process(_In_reads_(capacity()) const int *buf) {\n",
        "  consume(buf);\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["process"], "{source}");
    assert_eq!(
        analysis
            .facts
            .calls
            .iter()
            .map(|c| c.callee)
            .collect::<Vec<_>>(),
        ["consume"],
        "{source}"
    );
}

#[test]
fn guarded_method_signatures_own_one_body() {
    let source = concat!(
        "int work(int);\n",
        "#define NS_CLASS_AVAILABLE_IOS(n)\n",
        "NS_CLASS_AVAILABLE_IOS(14)\n",
        "@interface Host\n@end\n@implementation Host\n",
        "#if PHONE\n+ (int)render:(int)v phone:(int)n {\n",
        "#elif DESKTOP\n+ (int)render:(int)v desktop:(int)n {\n",
        "#endif\nreturn work(v + n); }\n@end\n",
    );
    let analysis = run_clean(source);
    assert!(type_names(&analysis).contains(&"Host"));
    assert_eq!(function_names(&analysis), ["render"]);
    let render = &analysis.facts.functions[0];
    assert_eq!(
        render.params.iter().map(|p| p.name).collect::<Vec<_>>(),
        ["v", "n"]
    );
    assert_eq!(render.sole_call, Some(0));
    assert!(!render.actionable_api());
    let same = source.replace("desktop:(int)n", "phone: /* label */ (int)n");
    assert!(run_clean(&same).facts.functions[0].actionable_api());
    assert_eq!(analysis.facts.calls[0].callee, "work");
    assert!(run(&source.replace("n); }", "n);")).parse_error.is_some());
}

#[test]
fn alternate_message_prefixes_share_the_tail_but_not_the_receiver() {
    let source = concat!(
        "@interface Host\n",
        "- (int)phone:(int)value done:(int)code;\n",
        "- (int)desktop:(int)value done:(int)code;\n@end\n",
        "void send(id left, id right, int x, int y, int z) {\n",
        "#if PHONE\n [left phone:x\n#else\n [right desktop:y\n#endif\n done:z]; }\n",
    );
    let analysis = run_clean(source);
    let calls = &analysis.facts.calls;
    assert_eq!(
        calls.iter().map(|c| c.callee).collect::<Vec<_>>(),
        ["phone", "desktop"]
    );
    for (call, owner, value) in [(&calls[0], "left", "x"), (&calls[1], "right", "y")] {
        assert_eq!(call.callee_root, Some(owner));
        let [first, last] = call.args.as_slice() else {
            panic!("wrong arguments: {call:?}")
        };
        assert_eq!(first.shape, ArgShape::Ident(value));
        assert_eq!(last.shape, ArgShape::Ident("z"));
    }
    for broken in [
        source.replace("done:z];", "done:];"),
        source.replace("done:z];", "done:z;"),
    ] {
        let result = run(&broken);
        assert!(
            !result.timed_out && result.parse_error.is_some(),
            "{broken}"
        );
    }
}

#[test]
fn a_guard_between_message_arguments_does_not_duplicate_the_call() {
    let analysis = run_clean(concat!(
        "@interface Host\n",
        "- (void)render:(int)v phone:(int)p done:(int)code;\n",
        "- (void)render:(int)v desktop:(int)d done:(int)code;\n@end\n",
        "void send(id obj, int v, int p, int d, int k) {\n [obj render:v\n",
        "#if PHONE\n phone:p\n#else\n desktop:d\n#endif\n done:k]; }\n",
    ));
    let [call] = analysis.facts.calls.as_slice() else {
        panic!("expected one message send")
    };
    assert_eq!((call.callee_root, call.callee), (Some("obj"), "render"));
    let [first, _, last] = call.args.as_slice() else {
        panic!("wrong arguments: {call:?}")
    };
    assert_eq!(first.shape, ArgShape::Ident("v"));
    assert_eq!(last.shape, ArgShape::Ident("k"));
}

#[test]
fn guarded_conditions_and_wrapped_messages_keep_their_operands() {
    let analysis = run_clean(concat!(
        "@interface API\n- (int)phone;\n- (int)desktop:(int)p;\n@end\n",
        "void verify(int);\nvoid notify(int);\nvoid perform(id obj, int n) {\n",
        "#if PHONE\n if (n > 1)\n#else\n if (n > 2)\n#endif\n {\n",
        "#if PHONE\n verify([obj phone\n#else\n notify([obj desktop:n\n#endif\n ]);\n }\n}\n",
    ));
    assert_eq!(function_names(&analysis), ["perform"]);
    assert_eq!(
        analysis
            .facts
            .calls
            .iter()
            .map(|c| (c.callee, c.args.len()))
            .collect::<Vec<_>>(),
        [("verify", 1), ("phone", 0), ("notify", 1), ("desktop", 1)]
    );
}

#[test]
fn a_shared_selector_tail_requires_an_argument_in_each_branch() {
    let source = "@interface Host\n- (int)ping;\n- (int)read:(int)n;\n@end\nint readValue(id a,id b,int x) {\nreturn\n#if PHONE\n [a ping\n#else\n [b read:x\n#endif\n ];\n}\n";
    let analysis = run_clean(source);
    assert_eq!(
        analysis
            .facts
            .calls
            .iter()
            .map(|c| (c.callee, c.args.len()))
            .collect::<Vec<_>>(),
        [("ping", 0), ("read", 1)]
    );
    let invalid = source.replace(" ];", " next:x];");
    let analysis = run(&invalid);
    assert!(
        !analysis.timed_out && analysis.parse_error.is_some(),
        "{invalid}"
    );
}

#[test]
fn a_separator_macro_finishes_the_do_body_before_while() {
    let analysis = run_clean(concat!(
        "#define EMIT(n, sep) work(n)\n",
        "void work(int);\n",
        "@interface Runner\n@end\n",
        "@implementation Runner\n",
        "- (void)run { do EMIT(1, (;)); while (0); work(2); }\n",
        "@end\n",
    ));
    assert_eq!(function_names(&analysis), ["run"]);
    let calls: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .map(|call| call.callee)
        .collect();
    assert_eq!(calls, ["work"]);
}

#[test]
fn implementation_helper_c_function_body_terminators_parse() {
    for source in [
        concat!(
            "@interface Store\n@end\n@implementation Store\n",
            "static int selectItem(int x) { return x + 1; }\n",
            "- (int)next { return selectItem(1); }\n@end\n"
        ),
        concat!(
            "@interface Store\n@end\n@implementation Store\n",
            "static int selectItem(int x) { return x + 1; };\n",
            "- (int)next { return selectItem(1); }\n@end\n"
        ),
        concat!(
            "@interface Store\n@end\n@implementation Store\n",
            "static int selectItem(int x) { return x + 1; };;\n",
            "- (int)next { return selectItem(1); }\n@end\n"
        ),
        concat!(
            "@interface Store\n@end\n@implementation Store\n",
            "static int selectItem(int x) { return x + 1; } /* note */;\n",
            "- (int)next { return selectItem(1); }\n@end\n"
        ),
        concat!(
            "@interface Store\n@end\n@implementation Store\n",
            "#if 1\nstatic int selectItem(int x) { return x + 1; };;\n#endif\n",
            "- (int)next { return selectItem(1); }\n@end\n"
        ),
        concat!(
            "@interface Store\n@end\n@implementation Store\n",
            "#ifdef AVAILABLE\nstatic int selectItem(int x) { return x + 1; };\n#endif\n",
            "- (int)next { return selectItem(1); }\n@end\n"
        ),
    ] {
        let analysis = run_clean(source);
        assert_eq!(
            function_names(&analysis),
            ["selectItem", "next"],
            "{source}"
        );
        let [call] = analysis.facts.calls.as_slice() else {
            panic!("expected only the helper call in:\n{source}");
        };
        assert_eq!(
            (call.callee, call.args.len()),
            ("selectItem", 1),
            "{source}"
        );
    }
    let broken = concat!(
        "@interface Store\n@end\n@implementation Store\n",
        "static int selectItem(int x) { return x + 1; };\n",
        "- (int)next { return selectItem(1); }\n",
        "@interface\n",
    );
    let rejected = run(broken);
    assert!(
        rejected.parse_error.is_some() && !rejected.timed_out,
        "a missing @end must be a parse error, not a timeout:\n{broken}"
    );
}
