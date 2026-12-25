//! Integration contracts linked as one test executable.
//!
//! Cargo otherwise links every root-level test file separately. Each syntax-dependent
//! executable carries the full grammar set, so repeating it multiplies link time, disk use,
//! and serial test boundaries. The same test bodies run under libtest parallelism here.

macro_rules! test_modules {
    ($($name:ident),+ $(,)?) => {
        $(mod $name;)+
        const TEST_MODULES: &[&str] = &[$(stringify!($name)),+];
    };
}

test_modules!(
    analyze_facts,
    cognitive_depth,
    custom_query_shape,
    error_surface,
    grammar_gaps,
    handler_facts,
    lean_recovery,
    macro_visibility,
    native_adapter_boundaries,
    ocaml_adapter_boundaries,
    precision_facts,
    qt_foreach,
    recursion_depth,
    role_regions,
    rust_handler_contract,
    rust_web_boundaries,
    script_adapter_boundaries,
    typescript_calls,
    typescript_globals,
    wired_languages,
);

#[test]
fn every_root_test_file_is_linked() {
    let tests = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut discovered: Vec<String> = std::fs::read_dir(&tests)
        .unwrap_or_else(|e| panic!("{}: {e}", tests.display()))
        .map(|entry| entry.unwrap_or_else(|e| panic!("test entry: {e}")).path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "rs"))
        .map(|path| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_else(|| panic!("{}: not a UTF-8 test name", path.display()))
                .to_owned()
        })
        .filter(|stem| stem != "integration")
        .collect();
    discovered.sort();
    let linked: Vec<String> = TEST_MODULES.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(discovered, linked, "every tests/*.rs file must be linked");
}
