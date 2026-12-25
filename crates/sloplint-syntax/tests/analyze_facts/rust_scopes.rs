use sloplint_core::facts::MutBinding;
use sloplint_core::lang::Lang;

use super::support::run_clean;

fn with_rust_bindings<R>(source: &str, read: impl FnOnce(&[MutBinding<'_>]) -> R) -> R {
    let analysis = run_clean(Lang::Rust, "case.rs", source);
    read(&analysis.facts.bindings)
}

fn named_all<'a>(found: &'a [MutBinding<'a>], name: &str) -> Vec<&'a MutBinding<'a>> {
    found
        .iter()
        .filter(|binding| binding.name == name)
        .collect()
}

#[test]
fn nested_block_let_declares_a_fresh_binding() {
    let source = "fn f(v: &[i32]) -> i32 {\n    let mut total = 0;\n    if !v.is_empty() {\n        let mut total = 1;\n        total += 2;\n    }\n    total += 3;\n    total\n}\n";
    with_rust_bindings(source, |found| {
        let totals = named_all(found, "total");
        assert_eq!(
            totals.len(),
            2,
            "inner and outer lets hold separate bindings: {found:?}"
        );
        assert_eq!(
            (totals[0].write_lines, totals[0].first_write_line),
            (1, 7),
            "post-block write lands on the outer binding, was 0 when the dead inner binding absorbed it: {found:?}"
        );
        assert_eq!(
            totals[0].last_write_line, 7,
            "outer span ends at the post-block write: {found:?}"
        );
        assert_eq!(
            (totals[1].write_lines, totals[1].first_write_line),
            (1, 5),
            "inner binding keeps only its own write: {found:?}"
        );
    });
}

#[test]
fn if_let_mut_pattern_write_stays_local() {
    let source = "fn f(o: Option<i32>) -> i32 {\n    let mut x = 0;\n    if let Some(mut x) = o {\n        x += 1;\n        x = 0;\n    }\n    x += 2;\n    x\n}\n";
    with_rust_bindings(source, |found| {
        let xs = named_all(found, "x");
        assert_eq!(
            xs.len(),
            2,
            "the if-let pattern declares its own binding, was 1 when mut binders were shadow-only: {found:?}"
        );
        assert_eq!(
            (
                xs[0].write_lines,
                xs[0].first_write_line,
                xs[0].last_write_line
            ),
            (1, 7, 7),
            "only the post-if write reaches the outer binding, was 3 when both arm writes leaked out: {found:?}"
        );
        assert_eq!(
            (
                xs[1].write_lines,
                xs[1].first_write_line,
                xs[1].last_write_line
            ),
            (2, 4, 5),
            "both arm writes land on the pattern binding, was missing when mut binders were shadow-only: {found:?}"
        );
    });
}

#[test]
fn for_mut_pattern_write_stays_local() {
    let source = "fn f() -> i32 {\n    let mut x = 0;\n    for mut x in 0..3 {\n        x += 1;\n        x = 0;\n    }\n    x += 2;\n    x\n}\n";
    with_rust_bindings(source, |found| {
        let xs = named_all(found, "x");
        assert_eq!(
            xs.len(),
            2,
            "the for pattern declares its own binding, was 1 when mut binders were shadow-only: {found:?}"
        );
        assert_eq!(
            (
                xs[0].write_lines,
                xs[0].first_write_line,
                xs[0].last_write_line
            ),
            (1, 7, 7),
            "only the post-loop write reaches the outer binding, was 3 when both body writes leaked out: {found:?}"
        );
        assert_eq!(
            (
                xs[1].write_lines,
                xs[1].first_write_line,
                xs[1].last_write_line
            ),
            (2, 4, 5),
            "both body writes land on the pattern binding, was missing when mut binders were shadow-only: {found:?}"
        );
    });
}

#[test]
fn if_let_body_write_to_other_name_reaches_outer_binding() {
    let source = "fn f(o: Option<i32>) -> i32 {\n    let mut y = 0;\n    if let Some(mut n) = o {\n        y += 1;\n    }\n    y += 2;\n    y\n}\n";
    with_rust_bindings(source, |found| {
        let ys = named_all(found, "y");
        assert_eq!(ys.len(), 1, "no inner declaration hides y: {found:?}");
        assert_eq!(
            (
                ys[0].write_lines,
                ys[0].first_write_line,
                ys[0].last_write_line
            ),
            (2, 4, 6),
            "both writes still reach the single outer binding: {found:?}"
        );
        let ns = named_all(found, "n");
        assert_eq!(
            (ns.len(), ns[0].write_lines),
            (1, 0),
            "the untouched pattern binder still declares a binding: {found:?}"
        );
    });
}

#[test]
fn closure_tuple_pattern_registers_every_identifier() {
    let source = "fn outer() {\n    let mut a = 0;\n    let f = |(mut a, b): (i32, i32)| {\n        a += b;\n        a\n    };\n    f((1, 2));\n}\n";
    with_rust_bindings(source, |found| {
        let aas = named_all(found, "a");
        assert_eq!(aas.len(), 1, "only the outer let declares a: {found:?}");
        assert_eq!(
            aas[0].write_lines, 0,
            "closure body writes stay on the closure parameter, was 1 when only the last identifier registered: {found:?}"
        );
    });
}

#[test]
fn let_initializer_write_reaches_the_prior_binding() {
    let source =
        "fn f() -> i32 {\n    let mut x = 0;\n    let mut x = { x += 1; x * 2 };\n    x\n}\n";
    with_rust_bindings(source, |found| {
        let xs = named_all(found, "x");
        assert_eq!(xs.len(), 2, "shadowing let keeps both bindings: {found:?}");
        assert_eq!(
            (xs[0].write_lines, xs[0].first_write_line),
            (1, 3),
            "initializer write names the prior binding, was 0 when the new binding saw its own initializer: {found:?}"
        );
        assert_eq!(
            xs[1].write_lines, 0,
            "new binding starts with no writes: {found:?}"
        );
    });
}

#[test]
fn destructuring_assignment_writes_each_target() {
    let source = "fn f(arr: [i32; 2]) {\n    let mut a = 0;\n    let mut b = 0;\n    (a, b) = (1, 2);\n    [a, b] = arr;\n}\n";
    with_rust_bindings(source, |found| {
        let aas = named_all(found, "a");
        let bs = named_all(found, "b");
        assert_eq!(aas.len(), 1, "one binding for a: {found:?}");
        assert_eq!(bs.len(), 1, "one binding for b: {found:?}");
        assert_eq!(
            (
                aas[0].write_lines,
                aas[0].first_write_line,
                aas[0].last_write_line
            ),
            (2, 4, 5),
            "tuple and array targets each write a, was 0 when destructuring roots were missed: {found:?}"
        );
        assert_eq!(
            (
                bs[0].write_lines,
                bs[0].first_write_line,
                bs[0].last_write_line
            ),
            (2, 4, 5),
            "tuple and array targets each write b, was 0 when destructuring roots were missed: {found:?}"
        );
    });
}

#[test]
fn nested_block_write_without_inner_shadow_still_reaches_the_outer_binding() {
    let source = "fn f() -> i32 {\n    let mut x = 0;\n    if true {\n        x += 1;\n    }\n    x += 2;\n    x\n}\n";
    with_rust_bindings(source, |found| {
        let xs = named_all(found, "x");
        assert_eq!(xs.len(), 1, "no inner declaration exists: {found:?}");
        assert_eq!(
            (
                xs[0].write_lines,
                xs[0].first_write_line,
                xs[0].last_write_line
            ),
            (2, 4, 6),
            "both writes still reach the single outer binding: {found:?}"
        );
        assert_eq!(xs[0].loop_depth, 0, "no loop frames involved: {found:?}");
    });
}

#[test]
fn if_let_non_mut_field_writes_leave_outer_alone() {
    let source = "fn f(o: Option<i32>) -> i32 {\n    let mut n = 0;\n    if let Some(n) = o {\n        n.count = 1;\n        n.total = 2;\n    }\n    n.count = 3;\n    n.count\n}\n";
    with_rust_bindings(source, |found| {
        let ns = named_all(found, "n");
        assert_eq!(
            ns.len(),
            1,
            "the non-mut binder stays shadow-only: {found:?}"
        );
        assert_eq!(
            (
                ns[0].write_lines,
                ns[0].first_write_line,
                ns[0].last_write_line
            ),
            (1, 7, 7),
            "then-body writes vanish through the shadow, was 3 when they leaked out: {found:?}"
        );
    });
}

#[test]
fn for_non_mut_field_writes_leave_outer_alone() {
    let source = "fn f(xs: &[i32]) -> i32 {\n    let mut n = 0;\n    for n in xs.iter_mut() {\n        n.x = 1;\n        n.y = 2;\n    }\n    n.x = 3;\n    n.x\n}\n";
    with_rust_bindings(source, |found| {
        let ns = named_all(found, "n");
        assert_eq!(
            ns.len(),
            1,
            "the non-mut binder stays shadow-only: {found:?}"
        );
        assert_eq!(
            (
                ns[0].write_lines,
                ns[0].first_write_line,
                ns[0].last_write_line
            ),
            (1, 7, 7),
            "loop-body writes vanish through the shadow, was 3 when they leaked out: {found:?}"
        );
    });
}

#[test]
fn if_let_non_mut_else_write_reaches_outer_binding() {
    let source = "fn f(o: Option<i32>) -> i32 {\n    let mut n = 0;\n    if let Some(n) = o {\n        n.count = 1;\n    } else {\n        n = 2;\n    }\n    n.count = 3;\n    n.count\n}\n";
    with_rust_bindings(source, |found| {
        let ns = named_all(found, "n");
        assert_eq!(
            ns.len(),
            1,
            "the non-mut binder stays shadow-only: {found:?}"
        );
        assert_eq!(
            (
                ns[0].write_lines,
                ns[0].first_write_line,
                ns[0].last_write_line
            ),
            (2, 6, 8),
            "only the else and post-if writes reach the outer binding, was 3 when then-body writes leaked out: {found:?}"
        );
    });
}

#[test]
fn match_non_mut_index_write_leaves_outer_alone() {
    let source = "fn f(v: Option<i32>) -> i32 {\n    let mut n = 0;\n    match v {\n        Some(n) => {\n            n[0] = 1;\n        }\n        None => {}\n    }\n    n[0] = 2;\n    n[0]\n}\n";
    with_rust_bindings(source, |found| {
        let ns = named_all(found, "n");
        assert_eq!(
            ns.len(),
            1,
            "the non-mut arm binder stays shadow-only: {found:?}"
        );
        assert_eq!(
            (
                ns[0].write_lines,
                ns[0].first_write_line,
                ns[0].last_write_line
            ),
            (1, 9, 9),
            "arm-body write vanishes through the shadow, was 2 when it leaked out: {found:?}"
        );
    });
}
#[test]
fn struct_field_shorthand_binds_in_both_walkers() {
    let source = "fn f(p: P, q: Q) -> i32 {\n    let mut x = 0;\n    let mut y = 0;\n    if let P { mut x, .. } = p {\n        x.a = 1;\n        x.b = 2;\n    }\n    if let Q { y, .. } = q {\n        y.a = 1;\n    }\n    x.a = 3;\n    y.a = 4;\n    x.a\n}\n";
    with_rust_bindings(source, |found| {
        let xs = named_all(found, "x");
        assert_eq!(
            xs.len(),
            2,
            "the mut shorthand pattern declares its own binding, was 1 when shorthand binders were skipped: {found:?}"
        );
        assert_eq!(
            (
                xs[0].write_lines,
                xs[0].first_write_line,
                xs[0].last_write_line
            ),
            (1, 11, 11),
            "only the post-if write reaches the outer binding, was 3 when both arm writes leaked out: {found:?}"
        );
        assert_eq!(
            (
                xs[1].write_lines,
                xs[1].first_write_line,
                xs[1].last_write_line
            ),
            (2, 5, 6),
            "both arm writes land on the shorthand pattern binding, was missing when shorthand binders were skipped: {found:?}"
        );
        let ys = named_all(found, "y");
        assert_eq!(
            ys.len(),
            1,
            "the non-mut shorthand binder stays shadow-only: {found:?}"
        );
        assert_eq!(
            (
                ys[0].write_lines,
                ys[0].first_write_line,
                ys[0].last_write_line
            ),
            (1, 12, 12),
            "arm-body write vanishes through the shadow, was 2 when it leaked out: {found:?}"
        );
    });
}

#[test]
fn tuple_struct_path_segments_are_not_binders() {
    let source = "fn f(s: S) -> i32 {\n    let mut shapes = 0;\n    if let shapes::Circle(mut r) = s {\n        r += 1;\n        shapes += 1;\n    }\n    shapes += 2;\n    shapes\n}\n";
    with_rust_bindings(source, |found| {
        let targets = named_all(found, "shapes");
        assert_eq!(
            targets.len(),
            1,
            "the path segment declares no shadow of its own: {found:?}"
        );
        assert_eq!(
            (
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (2, 5, 7),
            "arm and post-if writes both reach the outer binding, was 1 when the path segment shadowed it: {found:?}"
        );
        let rs = named_all(found, "r");
        assert_eq!(
            (rs.len(), rs[0].write_lines, rs[0].first_write_line),
            (1, 1, 4),
            "the mut payload binder still declares its own binding: {found:?}"
        );
    });
}

#[test]
fn tuple_write_stays_with_inner_mutable_binding() {
    let source = "fn f() {\n    let mut total = 0;\n    {\n        let (mut total, other) = (1, 2);\n        total += other;\n    }\n    total += 2;\n}\n";
    with_rust_bindings(source, |found| {
        let totals = named_all(found, "total");
        assert_eq!(
            totals
                .iter()
                .map(|b| (b.write_lines, b.first_write_line))
                .collect::<Vec<_>>(),
            [(1, 7), (1, 5)]
        );
    });
}

#[test]
fn immutable_reference_writes_do_not_extend_mutable_span() {
    let source = "fn f(x: &mut [i32]) {\n    let v = x;\n    v[0] = 1;\n    v[1] = 2;\n}\n";
    with_rust_bindings(source, |found| {
        let v = named_all(found, "v")[0];
        assert_eq!(v.write_lines, 0);
        let visible = v.visibility_bytes.as_ref().unwrap();
        assert_eq!(
            &source[visible.start as usize..visible.end as usize],
            "\n    v[0] = 1;\n    v[1] = 2;\n}"
        );
    });
}

#[test]
fn plain_let_then_let_mut_redeclares() {
    let source = "fn f() -> i32 {\n    let mut n = 0;\n    let n = 1;\n    let mut n = 2;\n    n += 3;\n    n\n}\n";
    with_rust_bindings(source, |found| {
        let ns = named_all(found, "n");
        assert_eq!(
            ns.iter()
                .map(|b| (b.pos.line, b.write_lines))
                .collect::<Vec<_>>(),
            [(2, 0), (3, 0), (4, 1)]
        );
        assert_eq!(
            (ns[0].write_lines, ns[0].first_write_line),
            (0, 2),
            "the outer binding keeps no writes: {found:?}"
        );
        assert_eq!(
            (
                ns[2].write_lines,
                ns[2].first_write_line,
                ns[2].last_write_line
            ),
            (1, 5, 5),
            "the redeclared let mut takes the later write: {found:?}"
        );
    });
}

#[test]
fn plain_let_struct_mut_field_declares() {
    let source =
        "fn f(s: S) -> i32 {\n    let S { mut x, .. } = s;\n    x += 1;\n    x += 2;\n    x\n}\n";
    with_rust_bindings(source, |found| {
        let xs = named_all(found, "x");
        assert_eq!(
            xs.len(),
            1,
            "the mut field of a plain let declares its binding, was 0 when the mut walker skipped field patterns: {found:?}"
        );
        assert_eq!(
            (
                xs[0].write_lines,
                xs[0].first_write_line,
                xs[0].last_write_line
            ),
            (2, 3, 4),
            "both writes land on the field binding: {found:?}"
        );
    });
}

#[test]
fn uppercase_mut_let_keeps_its_binding() {
    let source = "fn f() -> i32 {\n    let mut N = 0;\n    N += 1;\n    N += 2;\n    N\n}\n";
    with_rust_bindings(source, |found| {
        let ns = named_all(found, "N");
        assert_eq!(
            ns.len(),
            1,
            "a mut-bound name is a binder at any case, was 0 when the path filter ran on direct mut bindings: {found:?}"
        );
        assert_eq!(
            (
                ns[0].write_lines,
                ns[0].first_write_line,
                ns[0].last_write_line
            ),
            (2, 3, 4),
            "both writes land on the N binding: {found:?}"
        );
    });
}

#[test]
fn uppercase_const_pattern_registers_nothing() {
    let source = "fn f(o: Option<i32>) -> i32 {\n    let mut n = 0;\n    if let Some(MAX) = o {\n        n += 1;\n    }\n    n += 2;\n    n\n}\n";
    with_rust_bindings(source, |found| {
        let consts = named_all(found, "MAX");
        assert_eq!(
            consts.len(),
            0,
            "a constant pattern binds nothing: {found:?}"
        );
        let ns = named_all(found, "n");
        assert_eq!(ns.len(), 1, "no inner declaration hides n: {found:?}");
        assert_eq!(
            (
                ns[0].write_lines,
                ns[0].first_write_line,
                ns[0].last_write_line
            ),
            (2, 4, 6),
            "both writes still reach the single outer binding: {found:?}"
        );
    });
}

/// (write_lines, first_write_line, last_write_line) of every binding of \`name\`.
fn write_spans(found: &[MutBinding<'_>], name: &str) -> Vec<(u32, u32, u32)> {
    named_all(found, name)
        .iter()
        .map(|b| (b.write_lines, b.first_write_line, b.last_write_line))
        .collect()
}

#[test]
fn if_let_binder_ends_before_the_else_branch() {
    let source = "pub fn choose(input: Option<i32>) -> i32 {\n    let mut count = 10;\n    if let Some(mut count) = input {\n        count += 1;\n        return count;\n    } else {\n        count += 5;\n    }\n    count += 1;\n    count\n}\n";
    with_rust_bindings(source, |found| {
        assert_eq!(
            write_spans(found, "count"),
            [(2, 7, 9), (1, 4, 4)],
            "the else write and the later write belong to the outer binding: {found:?}"
        );
    });
}

#[test]
fn conditional_initializer_writes_reach_the_outer_binding() {
    let source = "fn f(input: Option<i32>) -> i32 {\n    let mut a = 0;\n    let mut b = 0;\n    let mut c = 0;\n    if let Some(mut a) = {\n        a += 1;\n        input\n    } {\n        a += 2;\n    }\n    while let Some(mut b) = {\n        b += 1;\n        input\n    } {\n        b += 2;\n    }\n    for mut c in {\n        c += 1;\n        [c]\n    } {\n        c += 2;\n    }\n    a + b + c\n}\n";
    with_rust_bindings(source, |found| {
        assert_eq!(write_spans(found, "a"), [(1, 6, 6), (1, 9, 9)], "{found:?}");
        assert_eq!(write_spans(found, "b"), [(1, 12, 12), (1, 15, 15)], "{found:?}");
        assert_eq!(write_spans(found, "c"), [(1, 18, 18), (1, 21, 21)], "{found:?}");
    });
}

#[test]
fn immutable_loop_binder_does_not_hide_iterator_writes() {
    let source = "fn f() -> i32 {\n    let mut c = 0;\n    for c in {\n        c += 1;\n        [c]\n    } {\n        drop(c);\n    }\n    c\n}\n";
    with_rust_bindings(source, |found| {
        assert_eq!(write_spans(found, "c"), [(1, 4, 4)], "{found:?}");
    });
}

#[test]
fn let_chain_binders_reach_later_conditions_and_the_success_block() {
    let source = "fn f(input: Option<i32>, mut o: Option<P>) -> i32 {\n    let mut count = 10;\n    let mut n = P::default();\n    if let Some(mut count) = input\n        && let Some(n) = o.as_mut()\n        && {\n            count += 1;\n            n.total = 1;\n            count > 0\n        }\n    {\n        count += 2;\n    } else {\n        count += 3;\n        n.total = 2;\n    }\n    count\n}\n";
    with_rust_bindings(source, |found| {
        assert_eq!(
            write_spans(found, "count"),
            [(1, 14, 14), (2, 7, 12)],
            "later conditions and the success block see the chain binder: {found:?}"
        );
        assert_eq!(
            write_spans(found, "n"),
            [(1, 15, 15)],
            "the immutable chain binder hides n until the else branch: {found:?}"
        );
    });
}

#[test]
fn later_immutable_chain_binder_hides_earlier_mutable_binder() {
    let source = "pub struct P { pub total: i32 }\nfn f(input: Option<P>, mut other: Option<P>) {\n    if let Some(mut n) = input\n        && let Some(n) = other.as_mut()\n    {\n        n.total = 1;\n    }\n}\n";
    with_rust_bindings(source, |found| {
        assert_eq!(
            write_spans(found, "n"),
            [(0, 3, 3)],
            "the later immutable binder hides the earlier mutable binder: {found:?}"
        );
    });
}

#[test]
fn later_mutable_chain_binder_overrides_earlier_immutable_binder() {
    let source = "pub struct P { pub total: i32 }\nfn f(input: Option<P>, other: Option<P>) {\n    if let Some(n) = input\n        && let Some(mut n) = other\n    {\n        n.total = 1;\n    }\n}\n";
    with_rust_bindings(source, |found| {
        assert_eq!(
            write_spans(found, "n"),
            [(1, 6, 6)],
            "the later mutable binder receives the write: {found:?}"
        );
    });
}

#[test]
fn struct_assignment_writes_each_field_target() {
    let source = "pub struct Pair { pub x: u8, pub y: u8 }\npub fn unpack(pair: Pair) -> (u8, u8) {\n    let mut x = 0;\n    let mut result = 0;\n    std::hint::black_box((x, result));\n    Pair { x, y: result } = pair;\n    (x, result)\n}\n";
    with_rust_bindings(source, |found| {
        assert_eq!(write_spans(found, "x"), [(1, 6, 6)], "{found:?}");
        assert_eq!(write_spans(found, "result"), [(1, 6, 6)], "{found:?}");
    });
}

#[test]
fn struct_assignment_reads_type_label_and_right_hand_side() {
    let source = "fn f(outer: Outer) {\n    let mut x = 0;\n    let mut y = 0;\n    let mut a = 0;\n    Outer {\n        pair: Pair { x, y: a },\n        tag: (a, _),\n    } = Outer { pair: Pair { x: y, y }, tag: (y, y) };\n}\n";
    with_rust_bindings(source, |found| {
        assert_eq!(write_spans(found, "x"), [(1, 6, 6)], "{found:?}");
        assert_eq!(
            write_spans(found, "a"),
            [(2, 6, 7)],
            "nested targets are written in source order: {found:?}"
        );
        assert_eq!(
            write_spans(found, "y"),
            [(0, 3, 3)],
            "neither the label nor the right-hand struct writes y: {found:?}"
        );
    });
}
