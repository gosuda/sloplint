//! Hand-built facts: the rules and the line index only read these public fields.

use sloplint_core::facts::{FileFacts, Function, Pos, Visibility};
use sloplint_core::finding::line_starts;
use sloplint_core::lang::Lang;

/// Facts for `source` with no functions, calls, or other sites.
pub fn facts_for(lang: Lang, path: &'static str, source: &'static str) -> FileFacts<'static> {
    FileFacts {
        lang,
        path,
        source,
        line_starts: line_starts(source),
        line_identities: std::collections::HashMap::new(),
        role: sloplint_core::role::CodeRole::Library,
        regions: Vec::new(),
        line_count: 0,
        package: "app".to_string(),
        is_generated: false,
        comments: Vec::new(),
        functions: Vec::new(),
        calls: Vec::new(),
        bindings: Vec::new(),
        imports: Vec::new(),
        types: Vec::new(),
        impls: Vec::new(),
        wildcard_arms: Vec::new(),
        handlers: Vec::new(),
        closure_scopes: Vec::new(),
        function_symbols: Default::default(),
        redundant_elses: Vec::new(),
        blocking_sleeps: Vec::new(),
        assertions: Vec::new(),
        field_copies: Vec::new(),
        field_copy_origins: std::collections::HashMap::new(),
        dynamic_symbols: Vec::new(),
        ambient: Vec::new(),
        body_comments: Vec::new(),
        type_module: None,
        barrel: None,
        has_inline_tests: false,
    }
}

/// A public, plain function at `pos`.
pub fn function(name: &'static str, pos: Pos) -> Function<'static> {
    Function {
        name,
        pos,
        doc: Vec::new(),
        doc_pos: None,
        visibility: Visibility::Exported,
        signature_forced: false,
        entry_point: false,
        in_test: false,
        is_overload: false,
        is_deprecated: false,
        is_decorated: false,
        is_trait_item: false,
        is_method: false,
        receiver: None,
        end_line: pos.line,
        has_value_return: false,
        params: Vec::new(),
        return_type: None,
        untyped_throws: false,
        missing_annotations: Vec::new(),
        cognitive: 0,
        max_depth: 0,
        body_start_byte: 0,
        end_byte: u32::MAX,
        shadow_params: Vec::new(),
        deepest_line: 0,
        sole_call: None,
    }
}

/// The position where `needle` first appears in `source`.
pub fn pos_of(source: &str, needle: &str) -> Pos {
    let Some(byte) = source.find(needle) else {
        panic!("{needle:?} is not in the source");
    };
    let line = source[..byte].matches('\n').count() + 1;
    Pos {
        line: u32::try_from(line).expect("small source"),
        byte: u32::try_from(byte).expect("small source"),
    }
}
