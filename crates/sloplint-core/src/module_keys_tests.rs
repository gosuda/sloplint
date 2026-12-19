use super::*;

fn shared(lang: Lang, path: &str, spec: &str) -> bool {
    let lib = library_keys(lang, path);
    let imp = import_keys(lang, path, spec);
    lib.iter().any(|key| imp.contains(key))
}

#[test]
fn huge_spec_yields_at_most_k_keys() {
    let spec = vec!["a"; 20_000].join(".");
    let keys = import_keys(Lang::Python, "tests/test_big.py", &spec);
    assert_eq!(keys.len(), MAX_KEY_SEGMENTS - 1);
}

#[test]
fn deep_library_yields_at_most_k_keys() {
    let path = format!("{}/deep.py", vec!["d"; 2_000].join("/"));
    assert!(library_keys(Lang::Python, &path).len() <= MAX_KEY_SEGMENTS);
}

#[test]
fn hyphen_and_underscore_segments_are_equal() {
    assert!(shared(
        Lang::Rust,
        "crates/log-core/src/tag.rs",
        "log_core::tag"
    ));
}

#[test]
fn nested_rust_module_matches_its_import() {
    assert!(shared(
        Lang::Rust,
        "crates/parser/src/rules/lexer.rs",
        "parser::rules::lexer"
    ));
}

#[test]
fn python_double_dot_resolves_against_importer_dir() {
    assert_eq!(
        import_keys(Lang::Python, "src/app/main.py", "..util"),
        library_keys(Lang::Python, "src/util.py")
    );
    assert_eq!(
        import_keys(Lang::Python, "tests/unit/test_x.py", "..core"),
        ["core"]
    );
}

#[test]
fn escaping_relative_imports_credit_no_in_root_module() {
    for (lang, importer, path) in [
        (Lang::TypeScript, "src/a.test.ts", "shared/util.ts"),
        (Lang::Tsx, "src/a.test.tsx", "shared/util.tsx"),
        (Lang::JavaScript, "src/a.test.js", "shared/util.js"),
        (Lang::Nim, "src/test_a.nim", "shared/util.nim"),
    ] {
        assert!(
            import_keys(lang, importer, "../../shared/util").is_empty(),
            "{lang:?}"
        );
        assert_eq!(
            import_keys(lang, importer, "../shared/util"),
            library_keys(lang, path),
            "{lang:?}"
        );
    }
    assert!(import_keys(Lang::TypeScript, "a.ts", "../util").is_empty());
    assert_eq!(
        import_keys(Lang::TypeScript, "src/a.ts", "../util"),
        ["util"]
    );
    assert!(import_keys(Lang::Python, "src/a_test.py", "...shared.util").is_empty());
    assert_eq!(
        import_keys(Lang::Python, "src/a_test.py", "..shared.util"),
        library_keys(Lang::Python, "shared/util.py")
    );
    assert!(import_keys(Lang::Python, "a_test.py", "..util").is_empty());
    assert_eq!(import_keys(Lang::Python, "a_test.py", ".util"), ["util"]);
}

#[test]
fn bare_import_covers_only_top_level_modules() {
    assert_eq!(import_keys(Lang::Python, "a/b/c.py", "utils"), ["utils"]);
    assert_eq!(
        library_keys(Lang::Python, "billing/utils.py"),
        ["billing/utils"]
    );
    assert!(!shared(Lang::Python, "billing/utils.py", "utils"));
}
#[test]
fn python_src_layout_module_drops_the_src_root() {
    assert_eq!(library_keys(Lang::Python, "src/tag.py"), ["tag"]);
    assert!(shared(Lang::Python, "src/tag.py", "tag"));
    assert!(shared(Lang::Python, "src/app/user.py", "app.user"));
    assert!(!shared(Lang::Python, "vendor/src/tag.py", "tag"));
}
#[test]
fn dotted_ts_basename_stays_one_segment() {
    assert!(
        library_keys(Lang::TypeScript, "src/app/user.service.ts")
            .contains(&"src/app/user.service".to_string())
    );
    assert!(shared(
        Lang::TypeScript,
        "src/app/user.service.ts",
        "../src/app/user.service"
    ));
}
#[test]
fn typescript_module_extension_import_covers_the_module() {
    for (path, spec) in [
        ("src/widget.mts", "./widget.mts"),
        ("src/widget.cts", "./widget.cts"),
    ] {
        assert!(shared(Lang::TypeScript, path, spec), "{spec}");
    }
}
#[test]
fn package_marker_files_key_their_directory() {
    assert_eq!(library_keys(Lang::Python, "pkg/__init__.py"), ["pkg"]);
    assert_eq!(
        library_keys(Lang::Rust, "crates/x/src/foo/mod.rs"),
        ["x/foo"]
    );
    assert_eq!(
        library_keys(Lang::TypeScript, "src/ui/index.ts"),
        ["src/ui"]
    );
}
#[test]
fn go_import_suffix_covers_nested_package() {
    let lib = library_keys(Lang::Go, "internal/tag/add.go");
    let imp = import_keys(
        Lang::Go,
        "cmd/app/app_test.go",
        "example.com/m/internal/tag",
    );
    assert_eq!(lib, ["internal/tag"]);
    assert!(imp.contains(&"internal/tag".to_string()));
}
#[test]
fn test_keys_strip_each_affix_form() {
    let cases = [
        (Lang::CSharp, "src/WidgetTests.cs", "src/Widget"),
        (Lang::Java, "src/ServiceTest.java", "src/Service"),
        (Lang::Scala, "src/serviceSpec.scala", "src/service"),
        (Lang::Rust, "widget_tests.rs", "widget"),
        (Lang::Rust, "widget_test.rs", "widget"),
        (Lang::Bash, "widget-test.sh", "widget"),
        (Lang::JavaScript, "src/service.test.js", "src/service"),
        (Lang::TypeScript, "src/service.spec.ts", "src/service"),
        (Lang::Ocaml, "src/service.test.ml", "src/service"),
        (Lang::PowerShell, "Deploy.Tests.ps1", "Deploy"),
        (Lang::Ruby, "widget_spec.rb", "widget"),
        (Lang::Bash, "widget-spec.sh", "widget"),
        (Lang::Python, "pkg/test_widget.py", "pkg/widget"),
        (Lang::R, "test-service.R", "service"),
        (Lang::Scala, "src/ServiceSuite.scala", "src/Service"),
        (Lang::Cpp, "src/widget_unittest.cc", "src/widget"),
        (Lang::PowerShell, "deploy.tests.ps1", "deploy"),
    ];
    for (lang, path, want) in cases {
        assert_eq!(test_keys(lang, path), [want], "affix in {path}");
    }
}
#[test]
fn test_keys_never_strip_to_an_empty_stem() {
    assert_eq!(test_keys(Lang::Java, "Test.java"), ["Test"]);
    assert_eq!(test_keys(Lang::Python, "pkg/tests.py"), ["pkg/tests"]);
}
#[test]
fn library_keys_keep_test_like_stems() {
    assert_eq!(library_keys(Lang::Scala, "src/Spec.scala"), ["src/Spec"]);
    assert_eq!(
        library_keys(Lang::Java, "src/ServiceTest.java"),
        ["src/ServiceTest"]
    );
}

#[test]
fn rust_root_crate_import_covers_module() {
    assert!(
        shared(Lang::Rust, "crates/app/src/store.rs", "app::store"),
        "crates layout via own name covers"
    );
    assert!(
        shared(Lang::Rust, "src/foo.rs", "crate::foo"),
        "root via crate covers"
    );
    assert!(
        !shared(Lang::Rust, "src/foo.rs", "mycrate::foo"),
        "root via package name cannot be proved"
    );
    assert!(
        !shared(Lang::Rust, "src/fs.rs", "std::fs"),
        "std must not cover src/fs.rs"
    );
    assert!(
        !shared(Lang::Rust, "src/de.rs", "serde::de"),
        "serde must not cover src/de.rs"
    );
}
#[test]
fn ts_alias_prefix_covers_src_root() {
    assert_eq!(
        import_keys(Lang::TypeScript, "test/foo.test.ts", "@/foo"),
        ["src/foo"]
    );
    assert!(
        shared(Lang::TypeScript, "src/foo.ts", "@/foo"),
        "before fix @/foo gave @/foo"
    );
    assert!(
        !shared(Lang::TypeScript, "src/foo.ts", "@scope/foo"),
        "@scope must not cover"
    );
    for spec in ["@/widget.ts", "~/widget.js"] {
        assert_eq!(
            import_keys(Lang::TypeScript, "test/widget.test.ts", spec),
            ["src/widget"],
            "extension in {spec}"
        );
    }
    assert_eq!(
        import_keys(Lang::TypeScript, "test/widget.test.ts", "@/widget.data"),
        ["src/widget.data"],
        "a dotted basename keeps its last part"
    );
}
#[test]
fn dotted_import_splits_for_jvm_langs() {
    assert!(
        shared(
            Lang::Java,
            "src/main/java/com/acme/Foo.java",
            "com.acme/Foo"
        ),
        "dots kept, Foo reported"
    );
    assert!(
        shared(
            Lang::Kotlin,
            "src/main/kotlin/com/acme/Foo.kt",
            "com.acme/Foo"
        ),
        "Kotlin kept dots"
    );
    assert!(
        !shared(
            Lang::Java,
            "src/main/java/com/acme/Unit.java",
            "com.acme/Foo"
        ),
        "Unit stays reported"
    );
}
#[test]
fn csharp_test_dir_suffix_stripped() {
    let lib = library_keys(Lang::CSharp, "src/Company.Lib/Widget.cs");
    let test = test_keys(Lang::CSharp, "src/Company.Lib.Tests/WidgetTests.cs");
    assert!(
        lib.iter().any(|key| test.contains(key)),
        "Tests dir hid Widget"
    );
    assert!(
        !library_keys(Lang::CSharp, "src/Company.Lib/Other.cs")
            .iter()
            .any(|key| test.contains(key)),
        "Other stays reported"
    );
}
#[test]
fn java_affix_it_suffix_only() {
    let lib = library_keys(Lang::Java, "src/main/java/com/acme/Foo.java");
    assert!(
        lib.iter()
            .any(|k| test_keys(Lang::Java, "src/main/java/com/acme/FooIT.java").contains(k)),
        "FooIT hid Foo"
    );
    assert!(
        !lib.iter()
            .any(|k| test_keys(Lang::Java, "src/main/java/com/acme/TestFoo.java").contains(k)),
        "TestFoo stays uncovered"
    );
    assert!(
        !library_keys(Lang::Java, "src/main/java/com/acme/Config.java")
            .iter()
            .any(|k| test_keys(Lang::Java, "src/main/java/com/acme/TestConfig.java").contains(k)),
        "TestConfig stays uncovered"
    );
    assert_eq!(test_keys(Lang::Java, "src/FOOIT.java"), ["src/FOOIT"]);
}
#[test]
fn csharp_dotted_dir_matches_dotted_import() {
    assert!(shared(
        Lang::CSharp,
        "src/Company.Lib/Widget.cs",
        "Company.Lib/Widget"
    ));
    assert!(!shared(
        Lang::CSharp,
        "src/Company.Lib/Other.cs",
        "Company.Lib/Widget"
    ));
}
#[test]
fn twin_python_modules_share_only_short_suffix() {
    assert!(shared(Lang::Python, "services/b/app/utils.py", "app.utils"));
    assert!(!shared(
        Lang::Python,
        "services/b/app/utils.py",
        "other.utils"
    ));
}
#[test]
fn explicit_index_imports_normalize_to_directory_keys() {
    let lib = library_keys(Lang::TypeScript, "src/widget/index.ts");
    assert_eq!(lib, ["src/widget"]);
    for spec in [
        "../src/widget/index",
        "../src/widget/index.js",
        "../src/widget/index.ts",
    ] {
        assert!(
            import_keys(Lang::TypeScript, "tests/widget.test.ts", spec)
                .contains(&"src/widget".to_string()),
            "spec {spec}"
        );
    }
}
#[test]
fn bare_relative_index_import_covers_root_index_module() {
    assert_eq!(library_keys(Lang::TypeScript, "src/index.ts"), ["src"]);
    assert_eq!(
        import_keys(Lang::TypeScript, "src/app.test.ts", "./index"),
        ["src"]
    );
}
#[test]
fn index_import_keys_never_cover_a_sibling_module() {
    let imp = import_keys(
        Lang::TypeScript,
        "tests/widget.test.ts",
        "../src/widget/index",
    );
    let other = library_keys(Lang::TypeScript, "src/widget/other.ts");
    assert_eq!(other, ["widget/other", "src/widget/other"]);
    assert!(!imp.iter().any(|key| other.contains(key)));
}
#[test]
fn python_and_rust_marker_imports_already_match() {
    assert!(shared(Lang::Python, "pkg/__init__.py", "pkg"));
    assert!(shared(Lang::Rust, "crates/x/src/foo/mod.rs", "crate::foo"));
}
#[test]
fn generic_imports_keep_trailing_index_segment() {
    assert!(
        import_keys(Lang::Go, "cmd/app/app_test.go", "./x/index").contains(&"x/index".to_string())
    );
}
#[test]
fn package_subpath_import_drops_source_extension() {
    assert_eq!(
        import_keys(Lang::TypeScript, "test/a.test.ts", "lib/widget.js"),
        ["lib/widget"]
    );
    assert!(shared(Lang::TypeScript, "lib/widget.ts", "lib/widget.js"));
    assert!(shared(
        Lang::TypeScript,
        "pkg/file.ts",
        "@scope/pkg/file.js"
    ));
}
#[test]
fn bare_package_name_keeps_its_last_part() {
    assert_eq!(
        import_keys(Lang::TypeScript, "test/a.test.ts", "chart.js"),
        ["chart.js"]
    );
    assert_eq!(
        import_keys(Lang::TypeScript, "test/a.test.ts", "@scope/chart.js"),
        ["@scope/chart.js"]
    );
}
#[test]
fn rust_crate_root_is_the_lib_file_directly_under_src() {
    assert_eq!(
        rust_crate_key("crates/log-core/src/tag.rs").as_deref(),
        Some("log_core")
    );
    assert!(rust_is_crate_root("crates/log-core/src/lib.rs"));
    assert!(!rust_is_crate_root("crates/log-core/src/tag.rs"));
    assert!(!rust_is_crate_root("crates/log-core/src/nested/lib.rs"));
    assert!(!rust_is_crate_root("crates/demo/src/demo/lib.rs"));
    assert!(!rust_is_crate_root("src/lib.rs"));
}
#[test]
fn rust_root_item_names_the_crate_and_one_root_name() {
    let importer = "crates/log-core/tests/t.rs";
    let item = |crate_key: &str, name: &'static str| Some((crate_key.to_string(), name));
    assert_eq!(
        rust_root_item(importer, "log_core/Tag"),
        item("log_core", "Tag")
    );
    assert_eq!(
        rust_root_item(importer, "crate/Tag"),
        item("log_core", "Tag")
    );
    assert_eq!(
        rust_root_item(importer, "other_crate/Tag"),
        item("other_crate", "Tag")
    );
    assert_eq!(rust_root_item(importer, "log_core::tag/Tag"), None);
    assert_eq!(rust_root_item(importer, "log_core"), None);
    assert_eq!(rust_root_item("tests/t.rs", "crate/Tag"), None);
}
#[test]
fn rust_module_keys_match_the_library_keys_of_the_reexport_source() {
    assert_eq!(
        rust_module_keys("log_core", "crate::sink::file"),
        library_keys(Lang::Rust, "crates/log-core/src/sink/file.rs")
    );
    assert_eq!(
        rust_module_keys("log_core", "self::emit"),
        library_keys(Lang::Rust, "crates/log-core/src/emit.rs")
    );
}
#[test]
fn racket_relative_requires_cover_same_dir_and_parent_modules() {
    assert!(shared(Lang::Racket, "sdsl/ifc/machine.rkt", "machine.rkt"));
    assert!(shared(
        Lang::Racket,
        "sdsl/synthcl/lang/typecheck.rkt",
        "../lang/typecheck.rkt"
    ));
}

#[test]
fn racket_require_never_covers_a_sibling_module() {
    let imp = import_keys(Lang::Racket, "sdsl/ifc/test.rkt", "machine.rkt");
    let other = library_keys(Lang::Racket, "sdsl/ifc/other.rkt");
    assert!(!imp.iter().any(|key| other.contains(key)));
}

#[test]
fn racket_dotted_stems_survive_import_resolution() {
    let imp = import_keys(Lang::Racket, "pkg/test/check.rkt", "../lib/api.js.rkt");
    let lib = library_keys(Lang::Racket, "pkg/lib/api.js.rkt");
    assert!(
        imp.iter().any(|key| lib.contains(key)),
        "a dotted Racket stem must meet its library, import {imp:?} library {lib:?}"
    );
    let sibling = library_keys(Lang::Racket, "pkg/lib/api.rkt");
    assert!(
        !imp.iter().any(|key| sibling.contains(key)),
        "the dotted import must not credit its undotted sibling, import {imp:?} sibling {sibling:?}"
    );
}

#[test]
fn racket_require_never_credits_a_same_named_file_elsewhere() {
    // A require of lib/api.rkt resolves to one file: full keys on both
    // sides keep it from crediting another api.rkt under a different
    // parent while the required file itself still matches.
    let imp = import_keys(Lang::Racket, "tests/check.rkt", "../lib/api.rkt");
    assert_eq!(imp, vec!["lib/api.rkt"]);
    let elsewhere = library_keys(Lang::Racket, "other/lib/api.rkt");
    assert_eq!(elsewhere, vec!["other/lib/api.rkt"]);
    assert!(!imp.iter().any(|key| elsewhere.contains(key)));
    let own = library_keys(Lang::Racket, "lib/api.rkt");
    assert!(imp.iter().any(|key| own.contains(key)));
}

#[test]
fn racket_test_keys_normalize_test_directories() {
    let lib = library_keys(Lang::Racket, "pkg/api.rkt");
    for test in [
        "tests/pkg/api_test.rkt",
        "test/pkg/api_test.rkt",
        "pkg/__tests__/api_test.rkt",
    ] {
        let evidence = test_keys(Lang::Racket, test);
        assert!(
            lib.iter().any(|key| evidence.contains(key)),
            "{test} must meet its library, evidence {evidence:?} library {lib:?}"
        );
    }
}

#[test]
fn nim_library_prefixes_name_no_project_module() {
    let lib = library_keys(Lang::Nim, "lib/std/os.nim");
    for spec in ["std/os", "pkg/std/os"] {
        let imp = import_keys(Lang::Nim, "tests/tos.nim", spec);
        assert!(
            !imp.iter().any(|key| lib.contains(key)),
            "{spec} names an installed module, not {lib:?}; import keys {imp:?}"
        );
    }
}

#[test]
fn nim_explicit_extension_covers_a_module_the_test_name_does_not() {
    let importer = "tests/test_responses.nim";
    let names = test_keys(Lang::Nim, importer);
    for (path, spec) in [
        ("service.nim", "service.nim"),
        ("lib/api.v2.nim", "../lib/api.v2.nim"),
    ] {
        let lib = library_keys(Lang::Nim, path);
        assert!(!names.iter().any(|key| lib.contains(key)));
        let imported = import_keys(Lang::Nim, importer, spec);
        assert_eq!(imported, lib, "{spec}");
    }
}

#[test]
fn nim_relative_and_bare_imports_meet_their_module() {
    let lib = library_keys(Lang::Nim, "src/util/strs.nim");
    for (importer, spec) in [
        ("src/app/main.nim", "../util/strs"),
        ("tests/tstrs.nim", "util/strs"),
    ] {
        let imp = import_keys(Lang::Nim, importer, spec);
        assert!(
            imp.iter().any(|key| lib.contains(key)),
            "{importer} importing {spec} must meet {lib:?}; import keys {imp:?}"
        );
    }
}
