//! Walker and parse-stage contracts observed through `analyze` only.

#[path = "analyze_facts/bash_scopes.rs"]
mod bash_scopes;
#[path = "analyze_facts/c_scopes.rs"]
mod c_scopes;
#[path = "analyze_facts/callback_functions.rs"]
mod callback_functions;
#[path = "analyze_facts/cpp_scopes.rs"]
mod cpp_scopes;
#[path = "analyze_facts/csharp_closures.rs"]
mod csharp_closures;
#[path = "analyze_facts/csharp_scopes.rs"]
mod csharp_scopes;
#[path = "analyze_facts/dafny_print_calls.rs"]
mod dafny_print_calls;
#[path = "analyze_facts/dart_scopes.rs"]
mod dart_scopes;
#[path = "analyze_facts/declaration_scopes.rs"]
mod declaration_scopes;
#[path = "analyze_facts/directive_docs.rs"]
mod directive_docs;
#[path = "analyze_facts/else_if_chains.rs"]
mod else_if_chains;
#[path = "analyze_facts/general_redundant_else.rs"]
mod general_redundant_else;
#[path = "analyze_facts/global_write_scope_end.rs"]
mod global_write_scope_end;
#[path = "analyze_facts/global_write_shadow.rs"]
mod global_write_shadow;
#[path = "analyze_facts/go_block_bindings.rs"]
mod go_block_bindings;
#[path = "analyze_facts/guarded_class.rs"]
mod guarded_class;
#[path = "analyze_facts/guarded_linkage.rs"]
mod guarded_linkage;
#[path = "analyze_facts/has_value_return.rs"]
mod has_value_return;
#[path = "analyze_facts/header_comment_chains.rs"]
mod header_comment_chains;
#[path = "analyze_facts/header_fallbacks.rs"]
mod header_fallbacks;
#[path = "analyze_facts/is_method.rs"]
mod is_method;
#[path = "analyze_facts/java_scopes.rs"]
mod java_scopes;
#[path = "analyze_facts/kotlin_scopes.rs"]
mod kotlin_scopes;
#[path = "analyze_facts/lean_interpolated_strings.rs"]
mod lean_interpolated_strings;
#[path = "analyze_facts/macro_attr.rs"]
mod macro_attr;
#[path = "analyze_facts/managed_test_sleeps.rs"]
mod managed_test_sleeps;
#[path = "analyze_facts/member_pointer.rs"]
mod member_pointer;
#[path = "analyze_facts/objc_scopes.rs"]
mod objc_scopes;
#[path = "analyze_facts/ocaml_r_scopes.rs"]
mod ocaml_r_scopes;
#[path = "analyze_facts/odin_scopes.rs"]
mod odin_scopes;
#[path = "analyze_facts/parse_budget.rs"]
mod parse_budget;
#[path = "analyze_facts/parse_error_position.rs"]
mod parse_error_position;
#[path = "analyze_facts/php_scopes.rs"]
mod php_scopes;
#[path = "analyze_facts/powershell_scopes.rs"]
mod powershell_scopes;
#[path = "analyze_facts/python_scopes.rs"]
mod python_scopes;
#[path = "analyze_facts/qt_access.rs"]
mod qt_access;
#[path = "analyze_facts/racket_requires.rs"]
mod racket_requires;
#[path = "analyze_facts/redundant_else.rs"]
mod redundant_else;
#[path = "analyze_facts/ruby_scopes.rs"]
mod ruby_scopes;
#[path = "analyze_facts/rust_imports.rs"]
mod rust_imports;
#[path = "analyze_facts/rust_mixed_line_roles.rs"]
mod rust_mixed_line_roles;
#[path = "analyze_facts/rust_scopes.rs"]
mod rust_scopes;
#[path = "analyze_facts/rust_test_sleeps.rs"]
mod rust_test_sleeps;
#[path = "analyze_facts/scala_scopes.rs"]
mod scala_scopes;
#[path = "analyze_facts/sole_call_forwarding.rs"]
mod sole_call_forwarding;
#[path = "analyze_facts/starlark_scopes.rs"]
mod starlark_scopes;
#[path = "analyze_facts/support.rs"]
pub(crate) mod support;
#[path = "analyze_facts/swift_scopes.rs"]
mod swift_scopes;
#[path = "analyze_facts/swift_throws.rs"]
mod swift_throws;
#[path = "analyze_facts/test_sleeps.rs"]
mod test_sleeps;
#[path = "analyze_facts/walk_scaling.rs"]
mod walk_scaling;
#[path = "analyze_facts/web_scopes.rs"]
mod web_scopes;
#[path = "analyze_facts/zig_scopes.rs"]
mod zig_scopes;
