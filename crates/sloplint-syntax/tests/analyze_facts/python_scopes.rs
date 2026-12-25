use sloplint_core::facts::MutBinding;
use sloplint_core::lang::Lang;

use super::support::run_clean;

fn with_python_bindings<R>(source: &str, read: impl FnOnce(&[MutBinding<'_>]) -> R) -> R {
    let analysis = run_clean(Lang::Python, "case.py", source);
    read(&analysis.facts.bindings)
}

fn named_all<'a>(found: &'a [MutBinding<'a>], name: &str) -> Vec<&'a MutBinding<'a>> {
    found
        .iter()
        .filter(|binding| binding.name == name)
        .collect()
}

#[test]
fn for_target_rebinds_the_function_binding() {
    let source = "def f(xs):\n    i = 0\n    for i in xs:\n        pass\n    i += 1\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "i");
        assert_eq!(
            targets.len(),
            1,
            "loop target reuses the function binding: {found:?}"
        );
        assert_eq!(
            (
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (2, 3, 5),
            "loop line and += line both write, was (1, 5, 5) when the loop target was ignored: {found:?}"
        );
    });
}

#[test]
fn loop_target_declares_the_first_binding() {
    let source = "def f(xs):\n    for i in xs:\n        pass\n    i += 1\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "i");
        assert_eq!(
            targets.len(),
            1,
            "loop target declares the binding, was 0 when it created nothing: {found:?}"
        );
        assert_eq!(
            (
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (1, 4, 4),
            "only the += line counts as a write after the loop declaration: {found:?}"
        );
    });
}

#[test]
fn walrus_writes_the_named_binding() {
    let source = "def f(xs):\n    x = 0\n    (x := len(xs))\n    return x\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "x");
        assert_eq!(
            targets.len(),
            1,
            "walrus reuses the function binding: {found:?}"
        );
        assert_eq!(
            (
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (1, 3, 3),
            "walrus line writes, was (0, 2, 2) when named_expression was ignored: {found:?}"
        );
    });
}

#[test]
fn comprehension_variable_records_nothing() {
    let source = "def f(xs):\n    ys = [i * 2 for i in xs]\n    return ys\n";
    with_python_bindings(source, |found| {
        assert!(
            named_all(found, "i").is_empty(),
            "comprehension variable stays local: {found:?}"
        );
        assert_eq!(
            named_all(found, "ys").len(),
            1,
            "the assignment target still binds: {found:?}"
        );
    });
}

#[test]
fn with_attribute_alias_binds_nothing() {
    let source =
        "def f(p):\n    with open(p) as self.fh:\n        pass\n    self.x = 1\n    self.x = 2\n";
    with_python_bindings(source, |found| {
        assert!(
            named_all(found, "self").is_empty(),
            "attribute alias binds no name, was 1 when identifiers were collected out of it: {found:?}"
        );
    });
}

#[test]
fn nested_with_alias_binds_once_on_its_own_line() {
    let source = "def f(a, b):\n    with a() as x:\n        with b() as y:\n            pass\n    return x\n";
    with_python_bindings(source, |found| {
        let inner = named_all(found, "y");
        assert_eq!(inner.len(), 1, "inner alias holds one binding: {found:?}");
        assert_eq!(
            (
                inner[0].write_lines,
                inner[0].first_write_line,
                inner[0].last_write_line
            ),
            (0, 3, 3),
            "outer statement must not rebind it, was (1, 3, 3) when the body was descended into: {found:?}"
        );
    });
}

#[test]
fn nonlocal_assignment_writes_the_enclosing_binding() {
    let source = "def outer():\n    total = 0\n    def inner(x):\n        nonlocal total\n        total = total + x\n        total = total + 1\n    return total\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "total");
        assert_eq!(
            targets.len(),
            1,
            "nonlocal assignment writes the enclosing binding instead of declaring a nested local, was 2 with a shadowing total at line 5: {found:?}"
        );
        assert_eq!(
            (
                targets[0].pos.line,
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (2, 2, 5, 6),
            "outer total absorbs both closure writes, was (2, 0, 2, 2) when the nested assignment declared a shadowing local: {found:?}"
        );
    });
}

#[test]
fn nested_assignment_without_nonlocal_stays_a_nested_local() {
    let source = "def outer():\n    total = 0\n    def inner(x):\n        total = total + x\n    return total\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "total");
        assert_eq!(
            targets.len(),
            2,
            "without nonlocal the nested assignment stays a local of the nested function: {found:?}"
        );
        let mut lines: Vec<(u32, u32, u32, u32)> = targets
            .iter()
            .map(|binding| {
                (
                    binding.pos.line,
                    binding.write_lines,
                    binding.first_write_line,
                    binding.last_write_line,
                )
            })
            .collect();
        lines.sort_unstable();
        assert_eq!(
            lines,
            vec![(2, 0, 2, 2), (4, 0, 4, 4)],
            "each function keeps its own total binding: {found:?}"
        );
    });
}

#[test]
fn nonlocal_nested_in_a_branch_still_routes_the_assignment() {
    let source = "def outer():\n    total = 0\n    def g():\n        if c:\n            nonlocal total\n        total = 1\n    return total\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "total");
        assert_eq!(
            targets.len(),
            1,
            "nonlocal inside a branch applies to the whole function body, was 2 with a shadowing total at line 6: {found:?}"
        );
        assert_eq!(
            (
                targets[0].pos.line,
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (2, 1, 6, 6),
            "outer total absorbs the closure write, was (2, 0, 2, 2) when the nested nonlocal was missed: {found:?}"
        );
    });
}

#[test]
fn global_subscript_and_attribute_writes_bind_nothing() {
    let source = "def outer():\n    cfg = {}\n    def inner():\n        global cfg\n        cfg[\"k\"] = 1\n        cfg.attr = 2\n    return cfg\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "cfg");
        assert_eq!(
            targets.len(),
            1,
            "global element writes declare no local: {found:?}"
        );
        assert_eq!(
            (
                targets[0].pos.line,
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (2, 0, 2, 2),
            "global element writes record nothing, was (2, 2, 5, 6) when the root leaked onto the enclosing local: {found:?}"
        );
    });
}

#[test]
fn except_alias_with_nonlocal_declares_no_nested_local() {
    let source = "def outer():\n    total = 0\n    def inner():\n        nonlocal total\n        try:\n            pass\n        except ValueError as total:\n            pass\n    return total\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "total");
        assert_eq!(
            targets.len(),
            1,
            "except alias with nonlocal declares no nested local, was 2 with a shadowing total at line 7: {found:?}"
        );
        assert_eq!(
            (
                targets[0].pos.line,
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (2, 0, 2, 2),
            "the walker records no write for a handler alias, so the outer total keeps its declaration state: {found:?}"
        );
    });
}

#[test]
fn nested_nonlocal_does_not_capture_the_outer_assignment() {
    let source = "def outer():\n    total = 0\n    def inner():\n        nonlocal total\n        total = 1\n    total = 2\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "total");
        assert_eq!(
            targets.len(),
            1,
            "a nonlocal in a nested def leaves the outer assignment alone, was 0 when the nested nonlocal leaked into the outer scan: {found:?}"
        );
        assert_eq!(
            (
                targets[0].pos.line,
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (2, 2, 5, 6),
            "outer total absorbs the closure write and its own rewrite: {found:?}"
        );
    });
}

#[test]
fn nonlocal_class_body_does_not_write_the_outer_binding() {
    let source = "def outer():\n    total = 0\n    def inner():\n        nonlocal total\n        class C:\n            total = 2\n        total = 1\n    return total\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "total");
        assert_eq!(
            targets.len(),
            1,
            "class-body total binds nothing instead of capturing later writes, was 2 with a shadowing total at line 6 when the class body declared a function local: {found:?}"
        );
        assert_eq!(
            (
                targets[0].pos.line,
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (2, 1, 7, 7),
            "outer total absorbs only the direct write, was (2, 2, 6, 7) when the class-body write routed outward: {found:?}"
        );
    });
}

#[test]
fn nonlocal_direct_write_still_reaches_the_outer_binding() {
    let source = "def outer():\n    total = 0\n    def inner():\n        nonlocal total\n        total = 1\n    return total\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "total");
        assert_eq!(
            targets.len(),
            1,
            "direct write keeps routing to the outer binding: {found:?}"
        );
        assert_eq!(
            (
                targets[0].pos.line,
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (2, 1, 5, 5),
            "outer total absorbs the direct closure write, was (2, 0, 2, 2) when the direct write declared a shadowing local: {found:?}"
        );
    });
}

#[test]
fn unpacking_binds_line3_and_line4_names_and_writes_each_root() {
    let source = "def f(pair):\n    cfg = {}\n    a, cfg[\"k\"] = pair\n    b, cfg.attr = pair\n";
    with_python_bindings(source, |found| {
        let a = named_all(found, "a");
        assert_eq!(
            a.len(),
            1,
            "first unpacking name holds one binding: {found:?}"
        );
        assert_eq!(
            (
                a[0].pos.line,
                a[0].write_lines,
                a[0].first_write_line,
                a[0].last_write_line
            ),
            (3, 0, 3, 3),
            "unpacking on line 3 declares a at line 3: {found:?}"
        );
        let b = named_all(found, "b");
        assert_eq!(
            b.len(),
            1,
            "second unpacking name holds one binding: {found:?}"
        );
        assert_eq!(
            (
                b[0].pos.line,
                b[0].write_lines,
                b[0].first_write_line,
                b[0].last_write_line
            ),
            (4, 0, 4, 4),
            "unpacking on line 4 declares b at line 4: {found:?}"
        );
        let cfg = named_all(found, "cfg");
        assert_eq!(
            cfg.len(),
            1,
            "subscript and attribute roots hold no extra binding: {found:?}"
        );
        assert_eq!(
            (
                cfg[0].pos.line,
                cfg[0].write_lines,
                cfg[0].first_write_line,
                cfg[0].last_write_line
            ),
            (2, 2, 3, 4),
            "cfg roots on lines 3 and 4 record one write per line: {found:?}"
        );
    });
}

#[test]
fn repeated_binding_records_first_write_on_line4_and_last_on_line5() {
    let source =
        "def f():\n    total = 0\n    seen = total\n    total = 1\n    total += 1\n    return seen\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "total");
        assert_eq!(
            targets.len(),
            1,
            "repeated assignments reuse the one binding: {found:?}"
        );
        assert_eq!(
            (
                targets[0].pos.line,
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (2, 2, 4, 5),
            "the line 4 reassignment and line 5 augmented write are the first and last writes: {found:?}"
        );
    });
}

#[test]
fn nested_list_unpacking_writes_the_attribute_root_but_not_the_index_read() {
    let source =
        "def f(pair):\n    cfg = {}\n    [a, [b, cfg.attr]] = pair\n    return (a[0], cfg[\"k\"], b)\n";
    with_python_bindings(source, |found| {
        let a = named_all(found, "a");
        assert_eq!(
            a.len(),
            1,
            "outer nested-list name holds one binding: {found:?}"
        );
        assert_eq!(
            (
                a[0].pos.line,
                a[0].write_lines,
                a[0].first_write_line,
                a[0].last_write_line
            ),
            (3, 0, 3, 3),
            "nested list declares a at line 3 and the index read on line 4 writes nothing: {found:?}"
        );
        let b = named_all(found, "b");
        assert_eq!(
            b.len(),
            1,
            "inner nested-list name holds one binding: {found:?}"
        );
        assert_eq!(
            (
                b[0].pos.line,
                b[0].write_lines,
                b[0].first_write_line,
                b[0].last_write_line
            ),
            (3, 0, 3, 3),
            "inner nested list declares b at line 3: {found:?}"
        );
        let cfg = named_all(found, "cfg");
        assert_eq!(
            cfg.len(),
            1,
            "attribute target and index read hold no extra cfg binding: {found:?}"
        );
        assert_eq!(
            (
                cfg[0].pos.line,
                cfg[0].write_lines,
                cfg[0].first_write_line,
                cfg[0].last_write_line
            ),
            (2, 1, 3, 3),
            "cfg.attr in the nested list writes cfg once and the cfg[\"k\"] read adds nothing: {found:?}"
        );
    });
}

#[test]
fn comma_separated_targets_write_each_root_in_source_order() {
    let source = "def f(pair):\n    a = 0\n    b = 0\n    c = 0\n    a, b, c = pair\n    return (a, b, c)\n";
    with_python_bindings(source, |found| {
        let order: Vec<&str> = found
            .iter()
            .map(|binding| binding.name)
            .filter(|name| matches!(*name, "a" | "b" | "c"))
            .collect();
        assert_eq!(
            order,
            vec!["a", "b", "c"],
            "comma-separated targets stay in source order: {found:?}"
        );
        for (name, expected) in [
            ("a", (2, 1, 5, 5)),
            ("b", (3, 1, 5, 5)),
            ("c", (4, 1, 5, 5)),
        ] {
            let targets = named_all(found, name);
            assert_eq!(
                targets.len(),
                1,
                "comma-separated target {name} reuses its binding: {found:?}"
            );
            assert_eq!(
                (
                    targets[0].pos.line,
                    targets[0].write_lines,
                    targets[0].first_write_line,
                    targets[0].last_write_line
                ),
                expected,
                "comma-separated target {name} writes on line 5: {found:?}"
            );
        }
    });
}

#[test]
fn nested_targets_keep_roots_and_ignore_index_reads() {
    let source = "def f(pair):\n    cfg = {}\n    a = 0\n    b = 0\n    index = 0\n    a, [b, cfg[\"k\"]] = pair\n    cfg.slot = pair\n    a[index] = pair\n    index = 1\n    return (a, b, cfg, index)\n";
    with_python_bindings(source, |found| {
        for (name, expected) in [
            ("a", (3, 2, 6, 8)),
            ("b", (4, 1, 6, 6)),
            ("cfg", (2, 2, 6, 7)),
            ("index", (5, 1, 9, 9)),
        ] {
            let targets = named_all(found, name);
            assert_eq!(
                targets.len(),
                1,
                "nested target keeps one {name} root binding: {found:?}"
            );
            assert_eq!(
                (
                    targets[0].pos.line,
                    targets[0].write_lines,
                    targets[0].first_write_line,
                    targets[0].last_write_line
                ),
                expected,
                "nested {name} root writes once and its index read writes nothing: {found:?}"
            );
        }
    });
}

#[test]
fn repeated_target_across_lines_keeps_first_and_last() {
    let source = "def f(pair):\n    a = 0\n    b = 0\n    a, b = pair\n    a, b = pair\n    return (a, b)\n";
    with_python_bindings(source, |found| {
        for (name, expected) in [("a", (2, 2, 4, 5)), ("b", (3, 2, 4, 5))] {
            let targets = named_all(found, name);
            assert_eq!(
                targets.len(),
                1,
                "repeated target {name} across lines reuses one binding: {found:?}"
            );
            assert_eq!(
                (
                    targets[0].pos.line,
                    targets[0].write_lines,
                    targets[0].first_write_line,
                    targets[0].last_write_line
                ),
                expected,
                "repeated target {name} keeps first write on line 4 and last on line 5: {found:?}"
            );
        }
    });
}

#[test]
fn unpacked_subscripts_write_the_root_on_each_line_once() {
    let source =
        "def f(pair):\n    items = [0, 0]\n    items[0], items[1] = pair\n    items[0] = 5\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "items");
        assert_eq!(
            targets.len(),
            1,
            "both subscript targets write the items binding: {found:?}"
        );
        assert_eq!(
            (
                targets[0].pos.line,
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (2, 2, 3, 4),
            "line 3 holds two writes to items and counts once, line 4 adds the second: {found:?}"
        );
    });
}

#[test]
fn multiline_unpacking_applies_mutation_and_rebinding_in_source_order() {
    let source = "def f(pair):\n    a = [0]\n    (a[0],\n     a) = pair\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "a");
        assert_eq!(
            targets.len(),
            1,
            "multiline unpacking reuses the existing a binding: {found:?}"
        );
        assert_eq!(
            (
                targets[0].pos.line,
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (2, 2, 3, 4),
            "the line 3 mutation precedes the line 4 rebinding: {found:?}"
        );
    });
}

#[test]
fn unpacking_a_binding_before_its_own_subscript_counts_the_mutation() {
    let source = "def f(pair):\n    a, a[0] = pair\n";
    with_python_bindings(source, |found| {
        let targets = named_all(found, "a");
        assert_eq!(
            targets.len(),
            1,
            "the unpacking target creates one a binding: {found:?}"
        );
        assert_eq!(
            (
                targets[0].pos.line,
                targets[0].write_lines,
                targets[0].first_write_line,
                targets[0].last_write_line
            ),
            (2, 1, 2, 2),
            "the binding and same-line subscript mutation both happen in the assignment: {found:?}"
        );
    });
}
