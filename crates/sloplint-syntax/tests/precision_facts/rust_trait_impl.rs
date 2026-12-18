use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{CustomRules, FileInput, Parsers, analyze};

fn forced_of(source: &str) -> Vec<(String, bool)> {
    let custom = CustomRules::compile(&[]).expect("empty custom rules compile");
    let input = FileInput {
        lang: Lang::Rust,
        path: "main.rs",
        source,
        role: CodeRole::Library,
    };
    let analysis = analyze(&mut Parsers::new(), &input, &custom);
    assert!(analysis.parse_error.is_none(), "rust parses");
    analysis
        .facts
        .functions
        .iter()
        .map(|f| (f.name.to_owned(), f.signature_forced))
        .collect()
}

fn forced_named(functions: &[(String, bool)], name: &str) -> bool {
    functions
        .iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("function {name} found"))
        .1
}

#[test]
fn generic_lifetime_trait_impl_method_is_forced() {
    let functions = forced_of(
        "struct ValueVisitor;\nimpl<'de> de::Visitor<'de> for ValueVisitor {\n    fn visit_some<D>(self, deserializer: D) -> bool {\n        let _ = deserializer;\n        true\n    }\n}\n",
    );
    assert!(
        forced_named(&functions, "visit_some"),
        "trait-impl method keeps a forced signature"
    );
}

#[test]
fn inherent_impl_method_is_not_forced() {
    let functions =
        forced_of("struct Counter;\nimpl Counter {\n    fn bump(&mut self) {\n    }\n}\n");
    assert!(
        !forced_named(&functions, "bump"),
        "inherent-impl method keeps a free signature"
    );
}

#[test]
fn nested_fn_inside_trait_impl_method_is_not_forced() {
    let functions = forced_of(
        "struct ValueVisitor;\nimpl<'de> de::Visitor<'de> for ValueVisitor {\n    fn visit_some<D>(self, deserializer: D) -> bool {\n        fn helper(ok: bool) -> bool {\n            ok\n        }\n        let _ = deserializer;\n        helper(true)\n    }\n}\n",
    );
    assert!(
        forced_named(&functions, "visit_some"),
        "outer trait-impl method keeps a forced signature"
    );
    assert!(
        !forced_named(&functions, "helper"),
        "nested fn keeps a free signature"
    );
}

fn impls_of(source: &str) -> Vec<(String, bool)> {
    let custom = CustomRules::compile(&[]).expect("empty custom rules compile");
    let input = FileInput {
        lang: Lang::Rust,
        path: "main.rs",
        source,
        role: CodeRole::Library,
    };
    let analysis = analyze(&mut Parsers::new(), &input, &custom);
    assert!(analysis.parse_error.is_none(), "rust parses");
    analysis
        .facts
        .impls
        .iter()
        .map(|i| (i.name.to_owned(), i.is_generic))
        .collect()
}

#[test]
fn concrete_generic_self_impls_are_not_generic() {
    let impls = impls_of(
        "impl sealed::FromStreamPriv<()> for () {}\n\
         impl<T: AsRef<str>> sealed::FromStreamPriv<T> for String {}\n\
         impl<T> sealed::FromStreamPriv<T> for Vec<T> {}\n\
         impl<K, V, S> sealed::FromStreamPriv<(K, V)> for HashMap<K, V, S> {}\n\
         impl<'a> Trait<'a> for &'a str {}\n\
         impl<const N: usize> Trait for [u8; N] {}\n\
         impl<T> Trait for mod_a::T {}\n",
    );
    assert_eq!(
        impls,
        vec![
            ("FromStreamPriv".to_string(), false),
            ("FromStreamPriv".to_string(), false),
            ("FromStreamPriv".to_string(), false),
            ("FromStreamPriv".to_string(), false),
            ("Trait".to_string(), false),
            ("Trait".to_string(), false),
            ("Trait".to_string(), false),
        ]
    );
}

#[test]
fn blanket_impls_stay_generic() {
    let impls = impls_of(
        "impl<T> Captures for T {}\n\
         impl<T: Clone> Trait<T> for T {}\n\
         impl<'a, T: Trait + ?Sized> Trait for &'a T {}\n\
         impl<T: ?Sized> Trait for &mut T {}\n\
         impl<T: ?Sized> Trait for *const T {}\n",
    );
    assert_eq!(
        impls,
        vec![
            ("Captures".to_string(), true),
            ("Trait".to_string(), true),
            ("Trait".to_string(), true),
            ("Trait".to_string(), true),
            ("Trait".to_string(), true),
        ]
    );
}
