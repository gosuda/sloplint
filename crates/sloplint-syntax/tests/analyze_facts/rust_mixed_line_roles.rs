//! A test attribute exempts its own item, not the whole line it sits on.
//!
//! R1: `#[test] fn ok() {} pub fn handle() {}` on one line marked the line as
//! a test region, so the exported item beside it inherited the exemption and
//! the same declarations split across two lines reported differently.

use sloplint_core::lang::Lang;
use sloplint_core::role::{CodeRole, role_at_position};

use super::support::run_clean;

fn role(source: &str, line: u32, column: u32) -> CodeRole {
    let facts = run_clean(Lang::Rust, "src/lib.rs", source).facts;
    role_at_position(facts.role, &facts.regions, line, column)
}

#[test]
fn a_mixed_line_marks_only_the_test_item() {
    let source = "#[test] fn ok() {} pub fn handle() {}\n";
    assert_eq!(
        role(source, 1, 9),
        CodeRole::Test,
        "the test item stays a test"
    );
    assert_eq!(
        role(source, 1, 27),
        CodeRole::Library,
        "the exported item beside it is library code"
    );
    assert_eq!(
        run_clean(Lang::Rust, "src/lib.rs", source).facts.role_at(1),
        CodeRole::Test,
        "whole-line budgeting still treats the mixed line as a test line"
    );
}

#[test]
fn the_reverse_order_resolves_each_item_by_its_span() {
    let source = "pub fn handle() {} #[test] fn ok() {}\n";
    assert_eq!(role(source, 1, 8), CodeRole::Library);
    assert_eq!(role(source, 1, 30), CodeRole::Test);
}

#[test]
fn an_item_wholly_inside_a_test_module_stays_exempt() {
    let source = "#[cfg(test)]\nmod tests {\n    fn handle() {}\n}\n";
    assert_eq!(
        role(source, 3, 8),
        CodeRole::Test,
        "a nested item keeps its exemption"
    );
}
