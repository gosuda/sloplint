use sloplint::{RunOptions, run};
use sloplint_core::config::{Mode, Strictness};
use sloplint_core::rules::RuleFilter;
use sloplint_core::suppress::RulePattern;

const RULE: &str = "slop/passthrough-wrapper";

fn check_uses(path: &str, declarations: &str, cases: &[(&str, &[u32])]) {
    let project = tempfile::tempdir().expect("isolated project");
    let root = project.path();
    let options = RunOptions {
        cwd: root.to_path_buf(),
        root: Some(root.to_path_buf()),
        strictness: Some(Strictness::Strict),
        mode: Some(Mode::Threshold),
        rule_filter: RuleFilter(vec![
            RulePattern::parse(RULE).expect("wrapper rule"),
            RulePattern::parse("meta/parse-error").expect("parse diagnostics"),
        ]),
        use_cache: false,
        jobs: 1,
        ..RunOptions::default()
    };
    for &(use_site, expected) in cases {
        std::fs::write(root.join(path), format!("{declarations}{use_site}")).expect("write input");
        let report = run(&options).expect("analyze input");
        assert_eq!(
            (report.summary.files, report.summary.skipped),
            (1, 0),
            "{path}"
        );
        let lines: Vec<_> = report
            .findings
            .iter()
            .map(|finding| {
                assert_eq!(&*finding.rule, RULE, "{path}: {use_site}");
                finding.line
            })
            .collect();
        assert_eq!(lines, expected, "{path}: {use_site}");
    }
}

#[test]
fn nim_style_variants_keep_the_same_binder_but_initial_case_matters() {
    check_uses(
        "probe.nim",
        "proc addValue(x: int): int = x + 1\nproc passValue(x: int): int = addValue(x)\nproc apply(f: proc(x: int): int): int = f(7)\n",
        &[
            (
                "proc outer(pass_value: proc(x: int): int): int =\n  let closure = proc(): int = apply(passValue)\n  closure()\n",
                &[2],
            ),
            (
                "proc outer(other: proc(x: int): int): int =\n  let closure = proc(): int = apply(passValue)\n  closure()\n",
                &[],
            ),
            ("let actual = apply(pass_value)\n", &[]),
            (
                "proc other(PassValue: proc(x: int): int): int = apply(passValue)\n",
                &[],
            ),
            (
                "proc helper(cb: proc(x: int): int, n: int): int = cb(n) + 2\nlet alternate = pass_value\n",
                &[],
            ),
        ],
    );
}

#[test]
fn python_comprehension_shadows_the_element_not_the_first_iterable_or_following_read() {
    check_uses(
        "probe.py",
        "def target(value): return value + 1\ndef relay(value): return target(value)\n",
        &[
            (
                "def visit(items):\n    return [abs(relay) for relay in items]\n",
                &[2],
            ),
            (
                "def visit(items):\n    values = [abs(relay) for relay in items]\n    return relay\n",
                &[],
            ),
            (
                "def visit():\n    return [relay for relay in [relay]]\n",
                &[],
            ),
            ("pairs = [abs(relay) for relay, _ in [(1,2)]]\n", &[2]),
            (
                "def use(xs): return [abs(relay) for x in xs for relay in x]\n",
                &[2],
            ),
            (
                "def use(xs): return [v for x in xs for v in [relay]]\n",
                &[],
            ),
            ("def use(xs): return [abs(relay) for x in xs]\n", &[]),
            ("def use(): return [f for f in (relay,)]\n", &[]),
            (
                "def choose(a,b): return (a,b)\ndef use(xs): return choose([abs(relay) for relay in xs], relay)\n",
                &[],
            ),
            (
                "def choose(a,b): return (a,b)\ndef use(xs): return choose(relay, [abs(relay) for relay in xs])\n",
                &[],
            ),
            (
                "def choose(a,b): return (a,b)\ndef use(xs): return choose([abs(relay) for relay in xs], [abs(relay) for relay in xs])\n",
                &[2],
            ),
        ],
    );
}

#[test]
fn starlark_parameter_and_loop_names_shadow_only_their_bodies() {
    check_uses(
        "probe.bzl",
        "def target(value):\n    return value + 1\ndef relay(value):\n    return target(value)\n",
        &[
            ("items = [(relay) for relay in [1, 2]]\n", &[3]),
            ("call = lambda relay: relay\n", &[3]),
            ("items = [(relay) for relay in [relay]]\n", &[]),
            ("call = lambda f = relay: f\n", &[]),
            ("x = [(relay) for i in [[2]] for relay in i]\n", &[3]),
            ("z = [(relay) for relay in [3]]\ny = relay\n", &[]),
            ("items = [(relay) for x in [1, 2]]\n", &[]),
            ("call = lambda f: relay\n", &[]),
        ],
    );
}

#[test]
fn catch_parameters_hide_wrappers_only_inside_the_handler() {
    check_uses(
        "probe.js",
        "function target(x) { return x + 1; }\nfunction relay(x) { return target(x); }\n",
        &[
            (
                "function choose() { try { throw target; } catch (relay) { return relay; } }\n",
                &[2],
            ),
            (
                "function choose() { try { return relay; } catch (relay) { return relay; } }\n",
                &[],
            ),
            (
                "function choose() { try {} catch (relay) {} return relay; }\n",
                &[],
            ),
            (
                "try { throw target; } catch (relay) { const f = relay; }\n",
                &[2],
            ),
            (
                "function inspect() { try { throw {relay:target}; } catch ({relay}) { return relay; } }\n",
                &[2],
            ),
            (
                "function inspect() { try { throw {relay:target}; } catch ({relay:local}) { return relay; } }\n",
                &[],
            ),
        ],
    );
}

#[test]
fn typescript_catch_binder_hides_wrapper_until_the_same_line_following_read() {
    check_uses(
        "probe.ts",
        "function target(x: number) { return x + 1; }\nfunction relay(x: number) { return target(x); }\n",
        &[
            (
                "function inspect() { try { throw target; } catch (relay) { return relay; } }\n",
                &[2],
            ),
            (
                "function inspect() { try {} catch (relay) {} return relay; }\n",
                &[],
            ),
            (
                "function inspect() { try {} catch (other) { return relay; } }\n",
                &[],
            ),
        ],
    );
}

#[test]
fn csharp_qualified_method_groups_escape_but_shadowing_parameters_and_invocations_do_not() {
    check_uses(
        "Probe.cs",
        "using System;\nclass Holder {\n    static int Target(int n) { return n + 1; }\n    public static int Relay(int n) { return Target(n); }\n",
        &[
            (
                "    public static Func<int,int> Pick(Func<int,int> Relay) { return Holder.Relay; }\n}\n",
                &[],
            ),
            (
                "    public static Func<int,int> Pick(Func<int,int> Relay) { return Relay; }\n}\n",
                &[4],
            ),
            (
                "    public static int Apply(int x) { return Holder.Relay(x) + 1; }\n}\n",
                &[4],
            ),
            (
                "    public static Func<int,int> Pick() { return Other.Relay; }\n}\nclass Other { public static int Relay(int a) { return a + 1; } }\n",
                &[4],
            ),
            (
                "    public static Func<int,int> Pick() { return Holder.Relay; }\n}\nclass Other { public static int Relay(int a) { return a + 1; } }\n",
                &[],
            ),
            (
                "    public static Func<int,int> Pick() { return Relay; }\n}\n",
                &[],
            ),
        ],
    );
}

#[test]
fn ocaml_recursive_binders_apply_to_their_rhs_while_nonrecursive_binders_do_not() {
    check_uses(
        "probe.ml",
        "let target x = x + 1\nlet relay x = target x\nlet apply f = f 7\n",
        &[
            (
                "let next = let rec relay = fun x -> apply (relay) + x in apply (relay)\n",
                &[2],
            ),
            (
                "let next = let relay = fun x -> apply (relay) + x in apply (relay)\n",
                &[],
            ),
            ("let next = let relay n = n + 2 in apply (relay)\n", &[2]),
            (
                "let next = let rec inner x = apply (relay) + x and other x = x in inner 5\n",
                &[],
            ),
        ],
    );
}

#[test]
fn racket_parallel_initializers_see_outer_names_but_sequential_bindings_and_quotes_do_not() {
    check_uses(
        "probe.rkt",
        "#lang racket\n(define (target x) (+ x 1))\n(define (relay x) (target x))\n",
        &[
            (
                "(define (select) (let ([relay target] [saved relay]) saved))\n",
                &[],
            ),
            (
                "(define (select) (let* ([relay target] [saved relay]) saved))\n",
                &[3],
            ),
            ("(define (select) '(let ([saved relay]) saved))\n", &[3]),
            (
                "(define (select) (let-values ([(saved) relay]) saved))\n",
                &[],
            ),
            (
                "(define (select) (let-values ([(relay) relay]) relay))\n",
                &[],
            ),
            ("(define (select) (let ([g relay]) (g 1)))\n", &[]),
        ],
    );
}

#[test]
fn lean_root_qualification_bypasses_a_local_parameter_for_values_not_calls() {
    check_uses(
        "Probe.lean",
        "def target (x : Nat) := x + 1\ndef relay (x : Nat) := target x\ndef apply (f : Nat → Nat) := f 7\n",
        &[
            (
                "def pick (relay : Nat → Nat) := apply _root_.relay + 1\n",
                &[],
            ),
            ("def pick (relay : Nat → Nat) := apply relay + 1\n", &[2]),
            ("def pick (n : Nat) := _root_.relay n + 1\n", &[2]),
            (
                "namespace Elsewhere\ndef relay (x : Nat) := x + 3\nend Elsewhere\ndef pick := apply Elsewhere.relay\n",
                &[2],
            ),
            ("def pick := apply relay\n", &[]),
        ],
    );
}

#[test]
fn csharp_namespaced_qualification_and_a_parameter_shadowing_a_type_name() {
    check_uses(
        "Owner.cs",
        "using System;\nnamespace Outer.Inner {\n class Stage {\n  static int Target(int x) { return x + 1; }\n  public static int Relay(int x) { return Target(x); }\n  public static Func<int,int> Pick(Func<int,int> Relay) { return Stage.Relay; }\n }\n}\n",
        &[("", &[])],
    );
    check_uses(
        "Owner.cs",
        "using System;\nnamespace Flow;\nclass Stage {\n    static int Target(int x) { return x + 1; }\n    public static int Relay(int x) { return Target(x); }\n    public static Func<int,int> Pick() { return Flow.Stage.Relay; }\n}\n",
        &[("", &[])],
    );
    check_uses(
        "Owner.cs",
        "using System;\nclass Stage {\n    static int Target(int x) { return x + 1; }\n    public static int Relay(int x) { return Target(x); }\n    public static Func<int,int> Pick(Other Stage) { return Stage.Relay; }\n}\nclass Other { public int Relay(int value) { return value * 3; } }\n",
        &[("", &[4])],
    );
}

#[test]
fn lean_root_qualification_and_sibling_namespace_qualification() {
    check_uses(
        "Scope.lean",
        "def helper (x : Nat) := x + 1\ndef relay (x : Nat) := helper x\nnamespace Sub\ndef relay (x : Nat) := x * 2\ndef used : Nat → Nat := _root_.relay\nend Sub\n",
        &[("", &[])],
    );
    check_uses(
        "Scope.lean",
        "def helper (x : Nat) := x + 1\ndef relay (x : Nat) := helper x\nnamespace Sub\ndef relay (x : Nat) := x * 2\nend Sub\ndef used : Nat → Nat := Sub.relay\n",
        &[("", &[2])],
    );
    check_uses(
        "Scope.lean",
        "namespace First\ndef helper (x : Nat) := x + 1\ndef relay (x : Nat) := helper x\nend First\nnamespace Second\ndef used : Nat → Nat := First.relay\nend Second\n",
        &[("", &[])],
    );
}

#[test]
fn ocaml_expired_local_bindings_and_a_recursive_group() {
    check_uses(
        "Probe.ml",
        "let target x = x + 1\nlet relay x = target x\nlet apply f = f 7\nlet first = let relay x = x * 2 in apply (relay)\nlet second = let relay x = x * 3 in apply (relay)\nlet real = apply (relay)\n",
        &[("", &[])],
    );
    check_uses(
        "Probe.ml",
        "let target x = x + 1\nlet relay x = target x\nlet apply f = f 7\nlet next = let rec relay x = x + 3 and inner x = apply (relay) + x in inner 5\n",
        &[("", &[2])],
    );
}

#[test]
fn python_dict_keys_and_parameter_defaults_read_the_outer_wrapper() {
    check_uses(
        "probe.py",
        "def target(value): return value + 1\ndef relay(value): return target(value)\n",
        &[
            ("handlers = {relay: 'run'}\n", &[]),
            ("handlers = {None: 'x', relay: 'run'}\n", &[]),
            ("def pick(relay=relay): return relay\n", &[]),
            ("def pick(x=relay):\n    relay = None\n    return x\n", &[]),
            ("def pick(relay):\n    return {relay: 'run'}\n", &[2]),
            ("def pick(relay: int): return relay + 1\n", &[2]),
            (
                "value = '''{\nheader\n'''\ndef use(relay: int): return relay + 2\n",
                &[2],
            ),
            ("foo = lambda config={relay:1}: config\n", &[]),
            ("def pick(relay): return 19\n", &[2]),
            (
                "def pick(relay):\n    def inner(relay=relay): return relay\n    return inner\n",
                &[2],
            ),
            ("def pick(relay, /): return relay\n", &[2]),
            ("def pick(*, relay): return relay\n", &[2]),
            ("def pick(*, relay=relay): return relay\n", &[]),
        ],
    );
}

#[test]
fn python_comprehension_targets_load_prior_loop_bindings() {
    check_uses(
        "probe.py",
        "def target(x): return x + 1\ndef relay(x): return target(x)\ndef register(v): return v + 2\n",
        &[
            (
                "def use(d, xs, ys): return [0 for relay in xs for d[register(relay)] in ys]\n",
                &[2],
            ),
            (
                "def use(d, xs, ys): return [0 for y in xs for d[register(relay)] in ys]\n",
                &[],
            ),
            (
                "def use(xs, ys): return [register(relay) for a in xs for relay in ys]\n",
                &[2],
            ),
            (
                "def use(d, pairs): return [0 for (d[relay], relay) in pairs]\n",
                &[2],
            ),
        ],
    );
}

#[test]
fn starlark_dict_keys_and_parameter_defaults_read_the_outer_wrapper() {
    check_uses(
        "probe.bzl",
        "def target(value):\n    return value + 1\ndef relay(value):\n    return target(value)\n",
        &[
            ("handlers = {relay: 'run'}\n", &[]),
            ("def pick(relay=relay):\n    return relay\n", &[]),
            ("def pick(relay):\n    return {relay: 'run'}\n", &[3]),
        ],
    );
}

#[test]
fn csharp_sibling_local_functions_are_flagged_per_overload() {
    check_uses(
        "Probe.cs",
        "class C {\n static void Target(int x) {}\n static void Target(string x) {}\n static void M() {\n",
        &[
            (
                "  { void Foo(int x) => Target(x); System.Action<int> f = Foo; }\n  { void Foo(string s) => Target(s); }\n }\n}\n",
                &[6],
            ),
            (
                "  { void Foo(int x) => Target(x); }\n  { void Foo(string s) => Target(s); }\n }\n}\n",
                &[5, 6],
            ),
            (
                "  { void Foo(int x) => Target(x); System.Action<int> f = Foo; }\n  { void Foo(string s) => Target(s); System.Action<string> g = Foo; }\n }\n}\n",
                &[],
            ),
        ],
    );
}

#[test]
fn csharp_type_pattern_binding_shadows_the_type_name() {
    check_uses(
        "Owner.cs",
        "namespace N {\n class T { public static void Foo(int x) => Real(x); static void Real(int x) {} }\n class H { public void Foo(int x) {} }\n",
        &[
            (
                " class C { void M(object o) { if(o is H T) { System.Action<int> f = T.Foo; } } }\n}\n",
                &[2],
            ),
            (
                " class C { void M(object o) { if(o is H h) { System.Action<int> f = T.Foo; } } }\n}\n",
                &[],
            ),
        ],
    );
}

#[test]
fn csharp_extension_and_inherited_method_groups_are_value_reads() {
    check_uses(
        "Probe.cs",
        "class H { public void Foo(int x) {} }\nstatic class Target { public static void Foo(H h,int x) {} }\nstatic class Ext { public static void Foo(this H h,int x) => Target.Foo(h,x); }\n",
        &[
            (
                "class Use { void M() { System.Action<H,int> f = Ext.Foo; } }\n",
                &[],
            ),
            ("", &[3]),
            (
                "class Use { void M() { H h = new H(); Ext.Foo(h, 1); } }\n",
                &[3],
            ),
        ],
    );
    check_uses(
        "Probe.cs",
        "class B { public void Foo(int x) => Real(x); static void Real(int x) {} }\n",
        &[
            (
                "class D : B { void M() { System.Action<int> f = this.Foo; } }\n",
                &[],
            ),
            (
                "class D { public void Foo(int x) {} void M() { System.Action<int> f = this.Foo; } }\n",
                &[1],
            ),
            ("class D : B { void M() { this.Foo(1); } }\n", &[1]),
        ],
    );
}

#[test]
fn csharp_generic_method_groups_are_value_reads_only_without_invocation() {
    check_uses(
        "Probe.cs",
        "class C {\n public static void Foo<T>(T x) => Real<T>(x);\n public static void Real<T>(T x) {}\n}\n",
        &[
            (
                "class Use { void M() { System.Action<int> f = C.Foo<int>; } }\n",
                &[],
            ),
            ("", &[2]),
            ("class Use { void M() { C.Foo<int>(1); } }\n", &[2]),
        ],
    );
}

#[test]
fn lean_scoped_paths_are_value_reads_unless_applied() {
    check_uses(
        "Probe.lean",
        "def g (x : Nat) : Nat := x\n",
        &[
            (
                "namespace N\ndef f (x : Nat) : Nat := g x\ndef ys (xs : List Nat) : List Nat := List.map N.f xs\nend N\n",
                &[],
            ),
            (
                "namespace N\ndef f (x : Nat) : Nat := g x\ndef ys : Nat := N.f 1\nend N\n",
                &[3],
            ),
            (
                "namespace N\ndef wrap (x : Nat) : Nat := g x\nend N\ndef foo (f : Nat → Nat := N.wrap) : Nat := f 1\n",
                &[],
            ),
            (
                "namespace N\ndef wrap (x : Nat) : Nat := g x\nend N\ndef foo (f : Nat → Nat := g) : Nat := f 1\n",
                &[3],
            ),
            (
                "namespace N\nnamespace Sub\ndef wrap (x : Nat) : Nat := g x\nend Sub\nend N\nopen N\ndef xs : List (Nat → Nat) := [Sub.wrap]\n",
                &[],
            ),
            (
                "namespace N\nnamespace Sub\ndef wrap (x : Nat) : Nat := g x\nend Sub\nend N\ndef xs : List (Nat → Nat) := [N.Sub.wrap]\n",
                &[],
            ),
            (
                "namespace N\nnamespace Sub\ndef wrap (x : Nat) : Nat := g x\nend Sub\nend N\ndef ys : Nat := N.Sub.wrap 1\n",
                &[4],
            ),
            (
                "namespace «a-b»\ndef helper : Nat := 1\nend «a-b»\nnamespace N\ndef wrap (x : Nat) : Nat := g x\nend N\ndef xs : List (Nat → Nat) := [N.wrap]\n",
                &[],
            ),
            (
                "namespace «a-b»\ndef helper : Nat := 1\nend «a-b»\nnamespace N\ndef wrap (x : Nat) : Nat := g x\nend N\ndef ys : Nat := N.wrap 1\n",
                &[6],
            ),
            (
                "namespace N\nmutual\ndef wrap (x : Nat) : Nat := g x\ndef other (y : Nat) : Nat := y\nend\nend N\ndef xs : List (Nat → Nat) := [N.wrap]\n",
                &[],
            ),
        ],
    );
}

#[test]
fn lean_bare_names_bind_to_the_enclosing_namespace_not_a_sibling() {
    check_uses(
        "Probe.lean",
        "def g (x : Nat) : Nat := x\ndef register (f : Nat → Nat) : Nat := f 0\nnamespace B\ndef wrap (x : Nat) : Nat := g x\nend B\n",
        &[
            (
                "namespace A\ndef wrap (x : Nat) : Nat := g x\ndef xs : Nat := register wrap\nend A\n",
                &[4],
            ),
            (
                "namespace A\ndef wrap (x : Nat) : Nat := g x\nend A\ndef xs : Nat := register A.wrap\n",
                &[4],
            ),
            (
                "namespace A\ndef wrap (x : Nat) : Nat := g x\ndef xs : Nat := register B.wrap\nend A\n",
                &[7],
            ),
        ],
    );
}

#[test]
fn lean_a_local_binding_shadowing_a_namespace_name_hides_its_paths() {
    check_uses(
        "Probe.lean",
        "def g (x : Nat) : Nat := x\nstructure S where\n  wrap : Nat → Nat\nnamespace N\ndef wrap (x : Nat) : Nat := g x\nend N\n",
        &[
            ("def foo (N : S) : List (Nat → Nat) := [N.wrap]\n", &[5]),
            ("def foo (s : S) : List (Nat → Nat) := [N.wrap]\n", &[]),
        ],
    );
}

#[test]
fn racket_module_aliases_quasiquotes_and_local_homonyms() {
    check_uses(
        "probe.rkt",
        "#lang racket\n(define (target x) (+ x 1))\n(define (relay x) (target x))\n",
        &[
            ("(define alias relay)\n(alias 1)\n", &[]),
            ("(define-values (alias) relay)\n(alias 1)\n", &[]),
            ("(define-values (a b) (values relay target))\n", &[]),
            ("(let ((f `(a ,relay))) (cadr f))\n", &[]),
            ("(let ((f '(a relay))) (cadr f))\n", &[3]),
            (
                "(define (holder) (define (relay y) y) (define alias relay) (alias 1))\n",
                &[3],
            ),
            (
                "(define (holder) (define (relay y) y) (let ((f relay)) (f 2)))\n",
                &[3],
            ),
            (
                "(define (holder) (define (relay y) y) (relay 1))\n(let ((f relay)) (f 2))\n",
                &[],
            ),
        ],
    );
}

#[test]
fn ocaml_record_puns_and_class_scopes_do_not_read_the_outer_wrapper() {
    check_uses(
        "Probe.ml",
        "let g (x : int) = x\ntype t = { f : int }\nlet f (x : int) = g x\n",
        &[
            (
                "let r : t = { f = 2 }\nlet s = match r with { f } -> f\nlet f (x : int) = x + 1\n",
                &[3],
            ),
            (
                "let r : t = { f = 2 }\nlet s = ((match r with { f } -> f), f)\n",
                &[],
            ),
        ],
    );
    check_uses(
        "Probe.ml",
        "let g x = x + 3\nlet f x = g x\n",
        &[
            (
                "class c =\n  let f x = x * 2 in\n  object\n    method get = f\n  end\nlet alias = f\n",
                &[],
            ),
            (
                "class c =\n  let f x = x * 2 in\n  object\n    method get = f\n  end\nlet alias = 0\n",
                &[2],
            ),
        ],
    );
}

#[test]
fn cpp_local_int_shadow_and_qualified_relay_callback() {
    check_uses(
        "example.cpp",
        "namespace A {\n int real(int);\n int relay(int x) { return real(x); }\n void take(int);\n",
        &[(
            " void test(int relay) { (void)relay; take(relay); }\n}\nnamespace B { int relay(int x) { return x+2; } }\n",
            &[3],
        )],
    );
    check_uses(
        "example.cpp",
        "namespace A {\n int real(int);\n int relay(int x) { return real(x); }\n void take(int (*)(int));\n",
        &[(
            " void test(int relay) { (void)relay; take(A::relay); }\n}\nnamespace B { int relay(int x) { return x+2; } }\n",
            &[],
        )],
    );
}

#[test]
fn lean_nearest_namespace_wins_over_open_only_when_defined_before_use() {
    check_uses(
        "Example.lean",
        "def incA (x : Nat) : Nat := x + 1\ndef incB (x : Nat) : Nat := x + 2\ndef applyOne (f : Nat → Nat) : Nat := f 0\nnamespace B\ndef relay (x : Nat) : Nat := incB x\nend B\n",
        &[
            (
                "namespace A\ndef relay (x : Nat) : Nat := incA x\nopen B\ndef use : Nat := applyOne relay\nend A\n",
                &[5],
            ),
            (
                "open B\nnamespace A\ndef relay (x : Nat) : Nat := incA x\ndef use : Nat := applyOne relay\nend A\n",
                &[5],
            ),
            (
                "namespace A\ndef relay (x : Nat) : Nat := incA x\nopen B\ndef use : Nat := applyOne B.relay\nend A\n",
                &[8],
            ),
            (
                "namespace A\nopen B\ndef use : Nat := applyOne relay\ndef relay (x : Nat) : Nat := incA x\nend A\n",
                &[10],
            ),
            (
                "open B\nnamespace A\ndef use : Nat := applyOne relay\ndef relay (x : Nat) : Nat := incA x\nend A\n",
                &[10],
            ),
            (
                "namespace A\ndef relay (x : Nat) : Nat := incA x\nnamespace Inner\ndef relay (x : Nat) : Nat := incB x\nopen B\ndef use : Nat := applyOne relay\nend Inner\nend A\n",
                &[5, 8],
            ),
            (
                "namespace C\ndef relay (x : Nat) : Nat := incB x\nend C\nnamespace A\ndef relay (x : Nat) : Nat := incA x\nopen B C\ndef use : Nat := applyOne relay\nend A\n",
                &[5, 8],
            ),
        ],
    );
}

#[test]
fn csharp_class_and_interface_bases_keep_the_inherited_method_group_owner() {
    check_uses(
        "Method.cs",
        "using System;\n\npublic interface IFace\n{\n    int F(int x);\n}\n\npublic class Base\n{\n    public int F(int x) => Target.Run(x);\n}\n\npublic static class Target\n{\n    public static int Run(int x) => x;\n}\n\npublic class Derived : Base, IFace\n{\n    public int M()\n    {\n",
        &[
            (
                "        Func<int, int> g = this.F;\n        return g(1);\n    }\n}\n",
                &[],
            ),
            (
                "        Func<int, int> g = Target.Run;\n        return g(1);\n    }\n}\n",
                &[10],
            ),
        ],
    );
}

#[test]
fn csharp_used_extension_overload_group_is_exempt_but_wholly_unused_group_is_flagged_per_overload()
{
    check_uses(
        "Method.cs",
        "using System;\n\npublic class Other { }\n\npublic static class Target\n{\n    public static int Run(Other o, int x) => x;\n    public static int Run(Other o, string x) => x.Length;\n}\n\npublic static class Ext\n{\n    public static int F(this Other o, int x) => Target.Run(o, x);\n    public static int F(this Other o, string x) => Target.Run(o, x);\n}\n\npublic class Use\n{\n    public static void M()\n    {\n",
        &[
            (
                "        Func<Other, string, int> g = Ext.F;\n        _ = g(new Other(), \"x\");\n    }\n}\n",
                &[],
            ),
            (
                "        Func<Other, int, int> g = Ext.F;\n        _ = g(new Other(), 1);\n    }\n}\n",
                &[],
            ),
            (
                "        Func<Other, string, int> g = Target.Run;\n        _ = g(new Other(), \"x\");\n    }\n}\n",
                &[13, 14],
            ),
        ],
    );
}

#[test]
fn csharp_switch_local_receiver_shadows_static_type_but_static_receiver_does_not() {
    check_uses(
        "Method.cs",
        "using System;\n\npublic class Other\n{\n    public int F(int x) => x + 1;\n    public static int Target(Other o, int x) => x;\n}\n\npublic static class Util\n{\n    public static int F(this Other o, int x) => Other.Target(o, x);\n}\n\npublic class C\n{\n    public void M(object o)\n    {\n        switch (o)\n        {\n            case Other _:\n",
        &[
            (
                "                Other Util = new Other();\n                Func<int, int> g = Util.F;\n                break;\n        }\n    }\n}\n",
                &[11],
            ),
            (
                "                Func<Other, int, int> g = Util.F;\n                break;\n        }\n    }\n}\n",
                &[],
            ),
        ],
    );
}

#[test]
fn racket_effective_templates_hash_value_and_let_return_shadowing() {
    check_uses(
        "probe.rkt",
        "#lang racket\n(define (real x) (+ x 1))\n(define (target x) (real x))\n",
        &[
            ("(define alias `(,target))\n", &[]),
            ("(define alias `(#,target))\n", &[3]),
            ("(define alias #`(#,target))\n", &[]),
            ("(define alias #`(,target))\n", &[3]),
            ("(define here (quasisyntax ((unsyntax target))))\n", &[]),
            ("(define here (quasisyntax ((unquote target))))\n", &[3]),
            ("(define table `#hash((,target . keep)))\n", &[3]),
            ("(define table `#hash((keep . ,target)))\n", &[]),
            ("(define alias (let ([x 3]) target))\n", &[]),
            ("(define alias (let ([target real]) target))\n", &[3]),
        ],
    );
}
