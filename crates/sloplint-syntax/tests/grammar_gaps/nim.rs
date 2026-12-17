use std::sync::LazyLock;

use sloplint_core::facts::{
    AmbientKind, ArgShape, AssertShape, FileFacts, ImportKind, PrimitiveKind, Visibility,
};
use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{CustomRules, FileInput, Parsers, analyze, is_generated};

static NO_CUSTOM: LazyLock<CustomRules> = LazyLock::new(|| CustomRules::compile(&[]).unwrap());

fn run_clean(source: &str) -> FileFacts<'_> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_nim::LANGUAGE.into())
        .unwrap();
    let tree = parser.parse(source, None).unwrap();
    let root = tree.root_node();
    assert!(!root.has_error(), "{}", root.to_sexp());
    let input = FileInput {
        lang: Lang::Nim,
        path: "gap.nim",
        source,
        role: CodeRole::Library,
    };
    let analysis = analyze(&mut Parsers::new(), &input, &NO_CUSTOM);
    assert_eq!(analysis.parse_error, None);
    analysis.facts
}

fn assert_rejected(source: &str) {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_nim::LANGUAGE.into())
        .unwrap();
    assert!(parser.parse(source, None).unwrap().root_node().has_error());
    let input = FileInput {
        lang: Lang::Nim,
        path: "gap.nim",
        source,
        role: CodeRole::Library,
    };
    let analysis = analyze(&mut Parsers::new(), &input, &NO_CUSTOM);
    assert!(!analysis.timed_out);
    assert!(analysis.parse_error.is_some());
}

#[test]
fn truncated_parameter_list_is_not_a_declaration() {
    assert_rejected("proc scale*(factor: int =\n");
}

#[test]
fn field_pragmas_allow_adjacent_entries_on_one_or_several_lines() {
    let facts = run_clean(
        r#"template desc(s: string) {.pragma.}
template label(s: string) {.pragma.}
template defaultValue(s: string) {.pragma.}
type T = object
  f* {.desc: "a"
       label: "b".}: int
type Inline = object
  f* {.desc: "a" label: "b".}: int
type Conf* = object
  output* {.
    desc: "Output file"
    label: "output",
    defaultValue: "out.log"
  .}: string
  level* {.desc: "Log level", label: "level".}: int
"#,
    );
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["T", "Inline", "Conf"]
    );
}

#[test]
fn a_pragma_entry_requires_a_value_after_the_colon() {
    assert_rejected("type T = object\n  f* {.desc: \"a\" label: .}: int\n");
}

#[test]
fn newlines_do_not_replace_commas_in_named_tuples() {
    run_clean("let pair = (desc: \"a\",\n            label: \"b\")\n");
    assert_rejected("let pair = (desc: \"a\"\n            label: \"b\")\n");
}

#[test]
fn adjacent_pragmas_do_not_make_commas_optional_inside_tuple_values() {
    let facts = run_clean(
        r#"template meta(info: tuple[name, help: string]) {.pragma.}
template label(s: string) {.pragma.}
type Options = object
  file* {.meta: (name: "f", help: "file")
          label: "output".}: string
"#,
    );
    assert!(facts.types.iter().map(|ty| ty.name).eq(["Options"]));
    assert_rejected(
        r#"template meta(info: tuple[name, help: string]) {.pragma.}
template label(s: string) {.pragma.}
type Options = object
  file* {.meta: (name: "f" help: "file")
          label: "output".}: string
"#,
    );
}

#[test]
fn pragma_separators_preserve_declarations_and_call_ownership() {
    for source in [
        r#"template desc(s:string) {.pragma.}
template label(s:string) {.pragma.}
type T = object
  f* {.desc: "a", label: "b".}: int
proc wrap*(x: int): int {.deprecated: "no",
  raises: [].} =
  helper(x)
proc neighbour*(y: string) =
  target(y)
"#,
        r#"template desc(s:string) {.pragma.}
template label(s:string) {.pragma.}
type T = object
  f* {.desc: "a" label: "b".}: int
proc wrap*(x: int): int {.deprecated: "no"
  raises: [].} =
  helper(x)
proc neighbour*(y: string) =
  target(y)
"#,
    ] {
        let facts = run_clean(source);
        assert!(
            facts
                .functions
                .iter()
                .filter(|f| f.exported())
                .map(|f| (f.name, f.sole_call))
                .eq([("wrap", Some(0)), ("neighbour", Some(1))]),
            "{source}"
        );
        assert!(
            facts
                .calls
                .iter()
                .map(|c| c.callee)
                .eq(["helper", "target"])
        );
        assert!(facts.types.iter().map(|ty| ty.name).eq(["T"]));
        assert!(facts.imports.is_empty());
    }
}

#[test]
fn grouped_parameters_and_method_pragmas_survive_lowering() {
    let facts = run_clean(
        r#"proc configure*(a, b: bool, c = false) = discard
func scale*(s: cstring, n: Natural, i: uint32, ratio: float64): int = 0
method visit*(node: Node) {.base.} = discard
method visit*(node: Leaf) = discard
proc retired*() {.deprecated: "use visit".} = discard
proc forward*(x: int): int
"#,
    );
    let functions = &facts.functions;
    assert_eq!(
        functions.iter().map(|f| f.name).collect::<Vec<_>>(),
        ["configure", "scale", "visit", "visit", "retired", "forward"]
    );
    assert!(functions.iter().all(|f| f.exported()));
    let params = &functions[0].params;
    assert_eq!(
        params
            .iter()
            .map(|p| (p.name, p.primitive_kind, p.bool_default))
            .collect::<Vec<_>>(),
        [
            ("a", PrimitiveKind::Bool, false),
            ("b", PrimitiveKind::Bool, false),
            ("c", PrimitiveKind::Other, true),
        ]
    );
    assert_eq!(
        functions[1]
            .params
            .iter()
            .map(|p| p.primitive_kind)
            .collect::<Vec<_>>(),
        [
            PrimitiveKind::Str,
            PrimitiveKind::Int,
            PrimitiveKind::Int,
            PrimitiveKind::Float
        ]
    );
    assert!(!functions[2].signature_forced);
    assert!(functions[3].signature_forced);
    assert!(functions[4].is_deprecated);
    assert_eq!(functions[5].return_type, Some("int"));
}

#[test]
fn generators_and_metaprogramming_routines_are_not_wrappers() {
    let facts = run_clean(
        "iterator values(x: int): int = yield x\nconverter toInt(x: Value): int = int(x)\ntemplate greet(x: string) = echo x\nmacro build(body: untyped): untyped = expand(body)\n",
    );
    assert_eq!(
        facts
            .functions
            .iter()
            .map(|f| (f.name, f.sole_call))
            .collect::<Vec<_>>(),
        [
            ("values", None),
            ("toInt", None),
            ("greet", None),
            ("build", None)
        ]
    );
}

#[test]
fn anonymous_routines_and_do_blocks_own_their_parameters() {
    let facts = run_clean(
        "let p = proc(x: int): int = x\nlet f = func(y: int): int = y\nlet i = iterator(z: int): int = yield z\nitems.apply do (v: int):\n  echo v\n",
    );
    assert_eq!(
        facts
            .functions
            .iter()
            .map(|f| (f.name, f.params[0].name))
            .collect::<Vec<_>>(),
        [("", "x"), ("", "y"), ("", "z"), ("", "v")]
    );
}

#[test]
fn trailing_comments_belong_to_the_next_header_only_at_its_indent() {
    let facts = run_clean(
        "# Parse file.\nproc parseFile*() =\n  ## Reads TOML.\n  discard\n  # Local note.\n# Load\n# settings.\nproc loadSettings*() =\n  discard\n  # Still inside.\nproc finish*() = discard\n",
    );
    assert_eq!(facts.functions[0].doc, ["# Parse file.", "## Reads TOML."]);
    assert_eq!(facts.functions[1].doc, ["# Load", "# settings."]);
    assert_eq!(facts.functions[1].doc_pos.unwrap().line, 6);
    assert!(facts.functions[2].doc.is_empty());
}

#[test]
fn variant_records_are_not_matches_and_only_closed_labels_have_a_wildcard() {
    let facts = run_clean(
        "type\n  Kind* = enum small, big\n  Shape = ref object\n    case kind*: Kind\n    of small: width*: int\n    else: discard\n  Pair = tuple[x, y: int]\n  Count = distinct int\n  Sized = concept x\n    x.len is int\nproc render(value: Kind) =\n  case value\n  of Kind.small, big: discard\n  else: discard\n  case 1\n  of 2: discard\n  else: discard\n",
    );
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["Kind", "Shape", "Pair", "Count", "Sized"]
    );
    assert_eq!(facts.types[0].visibility, Visibility::Exported);
    assert_eq!(facts.types[1].visibility, Visibility::Private);
    assert!(facts.types[4].abstraction);
    assert_eq!(facts.wildcard_arms.len(), 1);
    assert_eq!(facts.wildcard_arms[0].variant_count, 2);
    assert_eq!(facts.wildcard_arms[0].pos.line, 14);
}

#[test]
fn grouped_imports_keep_paths_and_only_pkg_has_an_external_root() {
    let facts = run_clean(
        "import std/[os, strutils], ui/button, ./local\nimport pkg/web/[client, headers]\nimport pkg/chronicles as log\nfrom helpers as h import render\nfrom math import nil\ninclude ../common\nexport button, render\n",
    );
    let imports = &facts.imports;
    assert_eq!(
        imports
            .iter()
            .map(|i| i.module.as_ref())
            .collect::<Vec<_>>(),
        [
            "std/os",
            "std/strutils",
            "ui/button",
            "./local",
            "pkg/web/client",
            "pkg/web/headers",
            "pkg/chronicles",
            "helpers",
            "math",
            "../common",
            "ui/button",
            "helpers"
        ]
    );
    assert_eq!(
        imports
            .iter()
            .filter_map(|i| i.external_root)
            .collect::<Vec<_>>(),
        ["web", "web", "chronicles"]
    );
    assert_eq!(
        (imports[6].kind, imports[6].alias),
        (ImportKind::Wildcard, Some("log"))
    );
    assert_eq!(
        (imports[7].kind, imports[7].alias),
        (ImportKind::Named, Some("h"))
    );
    assert_eq!(imports[8].kind, ImportKind::Namespace);
    assert_eq!(imports[9].kind, ImportKind::Wildcard);
    assert_eq!(
        imports
            .iter()
            .filter(|i| i.is_reexport)
            .map(|i| (i.module.as_ref(), i.name))
            .collect::<Vec<_>>(),
        [("ui/button", "button"), ("helpers", "helpers")]
    );
}

#[test]
fn equivalent_named_exports_keep_each_site_but_share_one_barrel_target() {
    let facts =
        run_clean("from bridge import renderPage\nexport render_page\nexport render_page\n");
    assert_eq!(
        facts
            .imports
            .iter()
            .filter(|i| i.is_reexport)
            .map(|i| (i.module.as_ref(), i.pos.line))
            .collect::<Vec<_>>(),
        [("bridge", 2), ("bridge", 3)]
    );
    assert_eq!(facts.barrel.unwrap().targets, [vec!["bridge.nim"]]);
}

#[test]
fn equivalent_module_and_alias_lookups_keep_distinct_source_paths() {
    let facts = run_clean(
        "import ui/pageTools, ui/page_tools as otherTools\nexport page_tools, pageTools, other_tools\n",
    );
    assert_eq!(
        facts
            .imports
            .iter()
            .filter(|i| i.is_reexport)
            .map(|i| (i.module.as_ref(), i.name, i.alias))
            .collect::<Vec<_>>(),
        [
            ("ui/pageTools", "pageTools", None),
            ("ui/page_tools", "page_tools", Some("otherTools"))
        ]
    );
    assert_eq!(
        facts.barrel.unwrap().targets,
        [vec!["ui/pageTools.nim"], vec!["ui/page_tools.nim"]]
    );
}

#[test]
fn prefixed_bracket_imports_keep_relative_paths_and_individual_aliases() {
    let facts = run_clean(
        "import ./[mexporta as a2, definitions as foo3]\nimport ../[tools, common as shared]\nexport foo3\n",
    );
    let modules: Vec<_> = facts
        .imports
        .iter()
        .map(|i| (i.module.as_ref(), i.name, i.alias, i.is_reexport))
        .collect();
    assert_eq!(
        modules,
        [
            ("./mexporta", "mexporta", Some("a2"), false),
            ("./definitions", "definitions", Some("foo3"), false),
            ("../tools", "tools", None, false),
            ("../common", "common", Some("shared"), false),
            ("./definitions", "definitions", Some("foo3"), true),
        ]
    );
    assert!(facts.imports.iter().all(|i| i.external_root.is_none()));
}

#[test]
fn command_dot_and_generic_calls_retain_the_callable_and_literal_runs() {
    let facts = run_clean(
        r#"echo fmt"start {value} end", &"key={value}"
stdout.writeLine("file: " & name)
render[int](x)
x.render[:int](y)
register(@[1], {1, 2}, (1, 2), [1], {"a": 1})
"#,
    );
    let calls = &facts.calls;
    assert_eq!(
        calls.iter().map(|c| c.callee).collect::<Vec<_>>(),
        [
            "echo",
            "fmt",
            "stdout.writeLine",
            "render",
            "x.render",
            "register",
        ]
    );
    assert_eq!(calls[0].args[0].shape, ArgShape::Str { longest_static: 6 });
    assert_eq!(calls[0].args[1].shape, ArgShape::Str { longest_static: 4 });
    assert_eq!(
        calls[2].args[0].shape,
        ArgShape::Concat { longest_static: 6 }
    );
    assert_eq!(calls[5].args.len(), 5);
    assert!(
        calls[5]
            .args
            .iter()
            .all(|arg| arg.shape == ArgShape::Collection)
    );
}

#[test]
fn sibling_indented_leading_dot_chain_preserves_every_method_call() {
    for chain in [
        "computeValue().withFirstKey().withSecondKey()",
        "computeValue()\n  .withFirstKey()\n  .withSecondKey()",
    ] {
        let source =
            format!("proc checkValue(): int =\n  let total = {chain}\n  echo total\n  total\n");
        let facts = run_clean(&source);
        let mut calls: Vec<_> = facts
            .calls
            .iter()
            .map(|call| call.callee.rsplit('.').next().unwrap())
            .collect();
        calls.sort_unstable();
        assert_eq!(
            calls,
            ["computeValue", "echo", "withFirstKey", "withSecondKey"]
        );
    }
    assert_rejected("proc checkValue(): int =\n  .withFirstKey()\n  0\n");
}

#[test]
fn generalized_strings_call_the_routine_with_a_raw_literal() {
    let facts = run_clean(
        r#"proc report() = stderr.writeLine"id="
let dir = getEnv"HOME"
echo r"plain", message"long input label"
"#,
    );
    let calls = &facts.calls;
    assert_eq!(
        calls.iter().map(|call| call.callee).collect::<Vec<_>>(),
        ["stderr.writeLine", "getEnv", "echo", "message"]
    );
    assert_eq!(facts.functions[0].sole_call, Some(0));
    assert_eq!(calls[0].args[0].shape, ArgShape::Str { longest_static: 3 });
    assert!(calls[1].initializes_binding);
    assert_eq!(facts.ambient[0].kind, AmbientKind::EnvRead);
    assert_eq!(calls[2].args[0].shape, ArgShape::Str { longest_static: 5 });
    assert_eq!(calls[3].args[0].shape, ArgShape::Str { longest_static: 16 });
}

#[test]
fn a_generalized_string_result_is_not_literal_log_text() {
    let facts = run_clean("echo message\"long input label\"\n");
    assert_eq!(facts.calls[0].args[0].shape, ArgShape::Other);
}

#[test]
fn qualified_strformat_interpolation_counts_only_static_runs() {
    let facts = run_clean(
        r#"echo strformat.fmt"request failed for {id}", other.fmt"request failed for {id}"
"#,
    );
    let args = &facts.calls[0].args;
    assert_eq!(args[0].shape, ArgShape::Str { longest_static: 19 });
    assert_eq!(args[1].shape, ArgShape::Other);
}

#[test]
fn a_generalized_string_and_trailing_do_block_belong_to_one_call() {
    let facts = run_clean("run\"label\" do (x: int): echo x\n");
    let calls = &facts.calls;
    assert_eq!(
        calls.iter().map(|call| call.callee).collect::<Vec<_>>(),
        ["run", "echo"]
    );
    assert_eq!(
        calls[0]
            .args
            .iter()
            .map(|arg| &arg.shape)
            .collect::<Vec<_>>(),
        [&ArgShape::Str { longest_static: 5 }, &ArgShape::CodeBody]
    );
}

#[test]
fn generalized_example_blocks_have_one_call_with_flags_and_a_body() {
    let facts = run_clean("runnableExamples\"flags\":\n  discard\n");
    assert_eq!(facts.role_at(2), CodeRole::Example);
    let [call] = facts.calls.as_slice() else {
        panic!("expected one example call: {:?}", facts.calls);
    };
    assert_eq!(call.callee, "runnableExamples");
    assert_eq!(
        call.args.iter().map(|arg| &arg.shape).collect::<Vec<_>>(),
        [&ArgShape::Str { longest_static: 5 }, &ArgShape::CodeBody]
    );
}

#[test]
fn only_runnable_examples_blocks_mark_their_lines_as_examples() {
    let facts = run_clean(
        r#"runnableExamples:
  echo "ok"
proc verify(ok: bool) =
  runnableExamples("-d:release"):
    doAssert 1 == 1
  assert ok
when isMainModule:
  runnableExamples("flags")
  assert ready
"#,
    );
    let regions: Vec<_> = facts
        .regions
        .iter()
        .map(|region| (region.start_line, region.end_line, region.role))
        .collect();
    assert_eq!(
        regions,
        [(1, 2, CodeRole::Example), (4, 5, CodeRole::Example)]
    );
    let roles: Vec<_> = facts
        .assertions
        .iter()
        .map(|assertion| facts.role_at(assertion.pos.line))
        .collect();
    assert_eq!(
        roles,
        [CodeRole::Example, CodeRole::Library, CodeRole::Library]
    );
}

#[test]
fn mutable_bindings_require_var_even_for_result() {
    let facts = run_clean(
        "var cache {.threadvar.}: int\nlet frozen = 1\nconst limit = 2\nproc implicit(): int =\n  result = frozen\n  result += limit\nproc explicit() =\n  var result = 1\n  inc result\n  cache = result\n",
    );
    assert_eq!(
        facts
            .bindings
            .iter()
            .map(|b| (b.name, b.pos.line, b.last_write_line))
            .collect::<Vec<_>>(),
        [("result", 8, 9)]
    );
    assert_eq!(
        facts
            .ambient
            .iter()
            .map(|a| (a.kind, a.name))
            .collect::<Vec<_>>(),
        [
            (AmbientKind::GlobalMutable, "cache"),
            (AmbientKind::GlobalWrite, "cache")
        ]
    );
}

#[test]
fn let_and_for_targets_hide_globals_only_inside_their_scope() {
    let facts = run_clean(
        "var box = Box()\nvar item = 0\nproc reset(items: var seq[int]) =\n  block:\n    let box = Box()\n    box.n = 1\n  box.n = 2\n  for item in items.mitems:\n    item = 1\n  item = 2\n",
    );
    let writes: Vec<_> = facts
        .ambient
        .iter()
        .filter(|site| site.kind == AmbientKind::GlobalWrite)
        .map(|site| (site.name, site.pos.line))
        .collect();
    assert_eq!(writes, [("box", 7), ("item", 10)]);
    assert!(facts.bindings.is_empty());
}

#[test]
fn grouped_shadows_do_not_extend_outer_mutable_spans() {
    let facts = run_clean(
        "proc reset(items: var seq[int]) =\n  var box = Box()\n  var item = 0\n  block:\n    let (n, box) = pair()\n    box.n = n\n  for i, item in items.mpairs:\n    item = i\n",
    );
    let spans: Vec<_> = facts
        .bindings
        .iter()
        .map(|binding| (binding.name, binding.last_write_line))
        .collect();
    assert_eq!(spans, [("box", 2), ("item", 3)]);
}

#[test]
fn quoted_search_paths_and_group_aliases_keep_their_module_names() {
    let facts = run_clean(
        "import \"../dist/nimony/src/lib\" / nifreader as rd\nimport std / [syncio, tables as tbl]\nexport tbl\n",
    );
    let modules: Vec<_> = facts
        .imports
        .iter()
        .map(|i| (i.module.as_ref(), i.name, i.alias, i.is_reexport))
        .collect();
    assert_eq!(
        modules,
        [
            (
                "../dist/nimony/src/lib/nifreader",
                "nifreader",
                Some("rd"),
                false
            ),
            ("std/syncio", "syncio", None, false),
            ("std/tables", "tables", Some("tbl"), false),
            ("std/tables", "tables", Some("tbl"), true),
        ]
    );
}

#[test]
fn dynamic_lookups_use_the_name_operand_not_a_module_or_handle() {
    let facts = run_clean(
        r#"discard macros.ident("literal")
discard dynlib.symAddr(handle, "entry")
discard handle.checkedSymAddr("entry")
discard newIdentNode(name)
discard macros.parseExpr(code)
discard parseStmt(code)
discard handle.checkedSymAddr(name)
"#,
    );
    let sites: Vec<_> = facts
        .dynamic_symbols
        .iter()
        .map(|site| (site.what, site.pos.line))
        .collect();
    assert_eq!(sites, [("newIdentNode", 4), ("checkedSymAddr", 7)]);
}

#[test]
fn named_symbol_operands_ignore_parameter_labels_and_library_handles() {
    let facts = run_clean(
        r#"discard ident(name = "fixed")
discard newIdentNode(i = "fixed")
discard dynlib.symAddr(name = "fixed", lib = handle)
discard checkedSymAddr(handle, name = "fixed")
discard handle.symAddr(name = "fixed")
discard ident(name = symbol)
discard newIdentNode(i = symbol)
discard symAddr(name = symbol, lib = handle)
discard handle.checkedSymAddr(name = symbol)
discard ident(`name` = symbol)
discard ident(`name` = "fixed")
"#,
    );
    let sites: Vec<_> = facts
        .dynamic_symbols
        .iter()
        .map(|site| (site.what, site.pos.line))
        .collect();
    assert_eq!(
        sites,
        [
            ("ident", 6),
            ("newIdentNode", 7),
            ("symAddr", 8),
            ("checkedSymAddr", 9),
            ("ident", 10)
        ]
    );
}

#[test]
fn named_arguments_keep_the_shape_of_their_value() {
    let facts = run_clean(
        r#"stderr.write("request completed successfully")
stderr.write(s = "request completed successfully")
stderr.write("request " & path)
stderr.write(s = "request " & path)
register(name = other)
register(name: other)
"#,
    );
    let shapes: Vec<_> = facts.calls.iter().map(|call| &call.args[0].shape).collect();
    assert_eq!(shapes[0], &ArgShape::Str { longest_static: 30 });
    assert_eq!(shapes[1], shapes[0]);
    assert_eq!(shapes[2], &ArgShape::Concat { longest_static: 8 });
    assert_eq!(shapes[3], shapes[2]);
    assert_eq!(shapes[4], &ArgShape::NamedIdent("other"));
    assert_eq!(shapes[5], shapes[4]);
}

#[test]
fn qualified_and_method_increments_write_their_target() {
    let facts = run_clean(
        "var a = 0\nvar b = 0\nvar c = 0\nvar obj = Counter()\nvar d = 0\nproc bump() =\n  system.inc(a)\n  b.inc()\n  c.dec(2)\n  obj.field.inc()\n  d.increment()\n",
    );
    let writes: Vec<_> = facts
        .ambient
        .iter()
        .filter(|site| site.kind == AmbientKind::GlobalWrite)
        .map(|site| (site.name, site.pos.line))
        .collect();
    assert_eq!(writes, [("a", 7), ("b", 8), ("c", 9), ("obj", 10)]);
}

#[test]
fn instantiated_increments_write_their_target() {
    let facts = run_clean(
        "var a = 0\nvar b = 0\nvar c = 0\nproc bump() =\n  inc[int, int](a)\n  system.dec[int, int](b, 2)\n  c.inc[int]()\n",
    );
    let writes: Vec<_> = facts
        .ambient
        .iter()
        .filter(|site| site.kind == AmbientKind::GlobalWrite)
        .map(|site| (site.name, site.pos.line))
        .collect();
    assert_eq!(writes, [("a", 5), ("b", 6), ("c", 7)]);
}

#[test]
fn named_assertions_classify_the_condition_independently_of_message_order() {
    let facts = run_clean(
        r#"doAssert(cond = ready)
assert(msg = "mismatch", cond = left != right)
doAssert(cond = false, msg = "unreachable")
assert(ready, msg = "not ready")
doAssert(ready, `msg` = "not ready")
assert(`msg` = "mismatch", `cond` = left != right)
"#,
    );
    let checks: Vec<_> = facts
        .assertions
        .iter()
        .map(|a| {
            (
                &a.shape,
                a.has_message,
                a.comparison,
                a.value_is_bool_literal,
            )
        })
        .collect();
    assert_eq!(
        checks,
        [
            (&AssertShape::BareName, false, false, false),
            (&AssertShape::TopEqNe, true, true, false),
            (&AssertShape::BareName, true, false, true),
            (&AssertShape::BareName, true, false, false),
            (&AssertShape::BareName, true, false, false),
            (&AssertShape::TopEqNe, true, true, false)
        ]
    );
}

#[test]
fn environment_access_includes_module_initialization() {
    let facts = run_clean(
        "putEnv(\"APP_MODE\", \"safe\")\nproc configure() =\n  if existsEnv(\"APP_MODE\"):\n    delEnv(\"APP_MODE\")\n",
    );
    let sites: Vec<_> = facts
        .ambient
        .iter()
        .map(|site| (site.kind, site.pos.line, site.in_function))
        .collect();
    assert_eq!(
        sites,
        [
            (AmbientKind::GlobalWrite, 1, None),
            (AmbientKind::EnvRead, 3, Some(0)),
            (AmbientKind::GlobalWrite, 4, Some(0)),
        ]
    );
}

#[test]
fn generated_markers_must_be_inside_header_comments() {
    for header in [
        "# @generated",
        "## @generated",
        "#[ outer #[ inner ]#\n@generated ]#",
        "##[ outer ##[ inner ]##\n@generated ]##",
    ] {
        assert!(is_generated(header.as_bytes(), Lang::Nim), "{header}");
    }
    for code in [
        "let name = \"# @generated\"",
        "#[ note ]# echo \"do not edit\"",
        "##[ note ]## echo \"do not edit\"",
        "// autogenerated",
    ] {
        assert!(!is_generated(code.as_bytes(), Lang::Nim), "{code}");
    }
}

#[test]
fn multiline_let_final_semicolon_before_return_preserves_functions() {
    let facts = run_clean(
        "proc total(): int =\n  let\n    a = 1\n    b = 2;\n  var\n    c = 3\n    d = 4;\n  return a + b + c + d\nproc after*(): int = 3\n",
    );
    assert_eq!(
        facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
        ["total", "after"]
    );
    assert!(facts.functions[1].exported());
    assert_rejected("let\n  a = 1\n  b = ;");
    assert_rejected("let\n  x = 1;\n  y = 2\necho x + y\n");
    assert_rejected("proc f() =\n  let x =\n  4\n  discard x\n");
}

#[test]
fn statement_expression_inside_call_parentheses_preserves_call_and_functions() {
    let facts = run_clean(
        "proc consume(n: int): int = n\nlet v = consume((\n  var n = 10\n  n = n + 2\n  n\n))\nlet w = consume((\n  # base value\n  let n = 10 # the seed\n  var m = n + 2\n  m\n))\nlet point = (x: 1, y: 2)\nlet variable = point.x\nlet letdown = variable + point.y\ndiscard letdown\nproc after*() = discard\n",
    );
    assert_eq!(
        facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
        ["consume", "after"]
    );
    assert!(facts.functions[1].exported());
    assert_eq!(
        facts.calls.iter().map(|c| c.callee).collect::<Vec<_>>(),
        ["consume", "consume"]
    );
    assert_rejected("let v = consume((\n  var n = 10\n  n =\n))\n");
    assert_rejected("let n = (\n  let i =\n  3\n  i + 1\n)\n");
}

#[test]
fn parenthesized_loop_and_if_keep_the_final_value_separate() {
    let facts = run_clean(
        "var n = 0\nlet first = (\n  while n < 2:\n    inc n\n  n\n)\nlet next = (\n  if n < 3: inc n\n  n\n)\nproc after*() = discard\n",
    );
    assert_eq!(
        facts.calls.iter().map(|c| c.callee).collect::<Vec<_>>(),
        ["inc", "inc"]
    );
    assert_eq!(
        facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
        ["after"]
    );
}

#[test]
fn qualified_type_name_keeps_only_the_tail_after_one_dot() {
    let facts = run_clean("type\n  mypackage.Foo = object\n  Other = proc (inp: Foo)\n");
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["Foo", "Other"]
    );
    assert_eq!(facts.types[0].visibility, Visibility::Private);
    assert_eq!(facts.types[0].pos.line, 2);
    assert_eq!(facts.types[0].pos.byte, 17);
    assert!(facts.functions.is_empty());
    assert!(facts.calls.is_empty());

    let facts = run_clean("type\n  Before = object\n  pkg.Generic[T] = object\n  After = object\n");
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["Before", "Generic", "After"]
    );

    let facts = run_clean("type\n  Before = object\n  pkg.`Quoted` = object\n  After = object\n");
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["Before", "Quoted", "After"]
    );

    let facts = run_clean("type\n  pkg.Forward\n");
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["Forward"]
    );

    let facts = run_clean("type\n  pkg.Sized[] = object\n");
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["Sized"]
    );

    let facts = run_clean("type pkg.do = object\n");
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["do"]
    );

    assert_rejected("type\n  pkg.sub.Foo = object\n");
    assert_rejected("type\n  pkg..Foo = object\n");
    assert_rejected("type\n  .Foo = object\n");
    assert_rejected("type\n  pkg. = object\n");
    assert_rejected("type\n  pkg.Foo* = object\n");
    assert_rejected("type\n  pkg.Foo =\n");
}

#[test]
fn generic_type_with_out_parameter_and_importcpp_pragma_is_a_type() {
    let facts = run_clean("type MyPtr[out T] {.importcpp: \"Name\".} = object\n");
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["MyPtr"]
    );
    assert_eq!(facts.types[0].visibility, Visibility::Private);
    assert!(facts.functions.is_empty());
    assert!(facts.calls.is_empty());
    assert_rejected("type MyPtr[out T {.importcpp: \"Name\".} = object\n");
}

#[test]
fn template_with_empty_statement_untyped_default_keeps_params_and_return() {
    let facts = run_clean(
        r#"template test(body: untyped, alt: untyped = (;), maxTries = 3): untyped =
  body
  alt
"#,
    );
    assert_eq!(
        facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
        ["test"]
    );
    assert_eq!(
        facts.functions[0]
            .params
            .iter()
            .map(|p| p.name)
            .collect::<Vec<_>>(),
        ["body", "alt", "maxTries"]
    );
    assert_eq!(facts.functions[0].return_type, Some("untyped"));
    assert_eq!(facts.functions[0].sole_call, None);
    assert!(facts.calls.is_empty());
    assert_rejected("template test(alt: untyped = (;\n");
}

#[test]
fn proc_type_with_lent_return_and_nimcall_pragma_captures_types_and_anonymous_proc() {
    let facts = run_clean(
        r#"type K = int
proc run() =
  type H = proc(): lent K {.nimcall.}
  let u = K(2)
  let h: H = proc(): lent K {.nimcall.} = u
"#,
    );
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["K", "H"]
    );
    assert_eq!(
        facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
        ["run", ""]
    );
    assert!(facts.functions[1].params.is_empty());
    assert_eq!(facts.functions[1].sole_call, None);
    assert_rejected("type H = proc(): lent K {.nimcall.\n");
}

#[test]
fn while_without_an_indented_body_rejects_a_sibling_and_a_comment_only_block() {
    fn assert_while_without_body_rejected(source: &str) {
        let input = FileInput {
            lang: Lang::Nim,
            path: "gap.nim",
            source,
            role: CodeRole::Library,
        };
        let analysis = analyze(&mut Parsers::new(), &input, &NO_CUSTOM);
        assert!(!analysis.timed_out);
        assert!(analysis.parse_error.is_some());
    }
    assert_while_without_body_rejected("proc f() =\n  while true:\n  discard\n");
    assert_while_without_body_rejected("while true:\n  # blank\n");

    let facts = run_clean("proc f() =\n  while true:\n    break\n  echo 1\n");
    assert_eq!(
        facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
        ["f"]
    );
    assert_eq!(
        facts.calls.iter().map(|c| c.callee).collect::<Vec<_>>(),
        ["echo"]
    );
    let call_line = facts.calls[0].pos.line;
    let call_byte = facts.calls[0].pos.byte;
    assert_eq!(call_line, 4);
    assert_eq!(facts.role_at(call_line), CodeRole::Library);
    let f = &facts.functions[0];
    assert!((f.body_start_byte..f.end_byte).contains(&call_byte));
}

#[test]
fn unquoted_else_is_rejected_while_quoted_and_member_else_are_names() {
    fn assert_bare_else_rejected(source: &str) {
        let input = FileInput {
            lang: Lang::Nim,
            path: "gap.nim",
            source,
            role: CodeRole::Library,
        };
        let analysis = analyze(&mut Parsers::new(), &input, &NO_CUSTOM);
        assert!(!analysis.timed_out);
        assert!(analysis.parse_error.is_some());
    }
    assert_bare_else_rejected("while true:\n  break\nelse: discard\n");
    assert_bare_else_rejected("else:\n  discard\n");

    let facts = run_clean("if true:\n  discard\nelse:\n  discard\n");
    assert!(
        facts
            .functions
            .iter()
            .all(|f| f.name.trim_matches('`') != "else")
    );
    assert!(
        facts
            .calls
            .iter()
            .all(|c| c.callee.trim_matches('`') != "else")
    );

    let facts = run_clean("proc `else`() = discard\n");
    assert!(
        facts
            .functions
            .iter()
            .any(|f| f.name.trim_matches('`') == "else")
    );

    let facts = run_clean("let `else` = 1\n");
    assert!(
        facts
            .functions
            .iter()
            .all(|f| f.name.trim_matches('`') != "else")
    );
    assert!(
        facts
            .calls
            .iter()
            .all(|c| c.callee.trim_matches('`') != "else")
    );

    let facts = run_clean("discard client.else()\n");
    assert!(facts.calls.iter().any(|c| c.callee == "client.else"));
    assert!(facts.calls.iter().all(|c| c.callee != "else"));
}

#[test]
fn anonymous_proc_argument_with_body_and_own_line_close_belongs_to_call() {
    let facts = run_clean(
        r#"proc send(fn: proc()) = fn()
proc run() =
  send(proc() =
    echo "ok"
    )
  echo "end"
"#,
    );
    assert_eq!(
        facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
        ["send", "run", ""]
    );
    assert_eq!(
        facts.functions[0]
            .params
            .iter()
            .map(|p| p.name)
            .collect::<Vec<_>>(),
        ["fn"]
    );
    assert_eq!(
        facts.calls.iter().map(|c| c.callee).collect::<Vec<_>>(),
        ["fn", "send", "echo", "echo"]
    );
    let closure = &facts.functions[2];
    let run = &facts.functions[1];
    let inner = &facts.calls[2];
    let next = &facts.calls[3];
    assert!((closure.body_start_byte..closure.end_byte).contains(&inner.pos.byte));
    assert!(!(closure.body_start_byte..closure.end_byte).contains(&next.pos.byte));
    assert!((run.body_start_byte..run.end_byte).contains(&inner.pos.byte));
    assert!((run.body_start_byte..run.end_byte).contains(&next.pos.byte));
    assert!(inner.pos.byte < next.pos.byte);
    assert_eq!(facts.calls[2].callee, "echo");
    assert_eq!(
        facts.calls[2].args[0].shape,
        ArgShape::Str { longest_static: 2 }
    );
    assert_rejected(
        r#"proc send(fn: proc()) = fn()
proc run() =
  send(proc() =
    echo "ok"
  echo "end"
"#,
    );
}

#[test]
fn parenthesized_anonymous_proc_own_line_close_preserves_following_export() {
    let facts = run_clean(
        "let x = (\n  var t = 2\n  proc() =\n    echo t\n    )\nproc after*() = discard\n",
    );
    assert!(facts.calls.iter().any(|c| c.callee == "echo"));
    assert!(
        facts
            .functions
            .iter()
            .any(|f| f.name == "after" && f.exported())
    );
    assert_rejected("let x = (\n  var f = proc =\n    echo 1\n    )\n");
}

#[test]
fn anonymous_case_pragma_variant_keeps_branch_without_discriminator() {
    fn assert_anon_variant(source: &str) {
        let facts = run_clean(source);
        assert_eq!(
            facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
            ["Node"]
        );

        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_nim::LANGUAGE.into())
            .unwrap();
        let tree = parser.parse(source, None).unwrap();
        let root = tree.root_node();
        assert_eq!(root.kind(), "source_file");
        assert!(!root.has_error(), "{}", root.to_sexp());

        fn children<'a>(node: tree_sitter::Node<'a>, kind: &str) -> Vec<tree_sitter::Node<'a>> {
            let mut cursor = node.walk();
            node.named_children(&mut cursor)
                .filter(|child| child.kind() == kind)
                .collect()
        }
        fn child<'a>(node: tree_sitter::Node<'a>, kind: &str) -> tree_sitter::Node<'a> {
            let owner = node.kind();
            children(node, kind)
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("{owner} must have a {kind}"))
        }
        fn descendants<'a>(
            node: tree_sitter::Node<'a>,
            kind: &str,
            out: &mut Vec<tree_sitter::Node<'a>>,
        ) {
            let mut cursor = node.walk();
            for descendant in node.named_children(&mut cursor) {
                if descendant.kind() == kind {
                    out.push(descendant);
                }
                descendants(descendant, kind, out);
            }
        }

        let type_declaration = child(child(root, "type_section"), "type_declaration");
        let mut symbols = Vec::new();
        descendants(type_declaration, "type_symbol_declaration", &mut symbols);
        assert_eq!(symbols.len(), 1, "{}", root.to_sexp());
        let name = symbols[0]
            .child_by_field_name("name")
            .expect("type_symbol_declaration must have a name field");
        assert_eq!(name.kind(), "identifier");
        assert_eq!(name.utf8_text(source.as_bytes()).unwrap(), "Node");

        let mut variants = Vec::new();
        descendants(type_declaration, "variant_declaration", &mut variants);
        assert_eq!(variants.len(), 1, "{}", root.to_sexp());
        let variant = variants[0];
        fn assert_no_missing_nodes(node: tree_sitter::Node<'_>) {
            assert!(!node.is_missing(), "{}", node.to_sexp());
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                assert_no_missing_nodes(child);
            }
        }
        assert_no_missing_nodes(variant);

        let mut discriminator_declarations = Vec::new();
        descendants(
            variant,
            "variant_discriminator_declaration",
            &mut discriminator_declarations,
        );
        assert!(
            discriminator_declarations.is_empty(),
            "{}",
            variant.to_sexp()
        );

        let pragma = variant
            .child_by_field_name("pragma")
            .expect("variant_declaration must have a pragma field");
        assert_eq!(pragma.kind(), "pragma_list");
        assert_eq!(pragma.utf8_text(source.as_bytes()).unwrap(), "{.size: 1.}");

        let branches = children(variant, "of_branch");
        assert_eq!(branches.len(), 1, "{}", variant.to_sexp());
        assert_eq!(
            variant.child_by_field_name("alternative"),
            Some(branches[0]),
            "{}",
            variant.to_sexp()
        );
        let mut labels = Vec::new();
        descendants(branches[0], "identifier", &mut labels);
        assert_eq!(
            labels
                .iter()
                .map(|label| label.utf8_text(source.as_bytes()).unwrap())
                .collect::<Vec<_>>(),
            ["Item"]
        );
    }

    assert_anon_variant(
        "type Node = object\n  case {.size: 1.}\n  of Item: discard\n  name: string\n",
    );
    assert_anon_variant(
        "type Node = object\n  case {.size: 1.}:\n  of Item: discard\n  name: string\n",
    );
    assert_rejected("type Node = object\n  case {.size: 1.}\n  of : discard\n  name: string\n");
}

#[test]
fn mixed_variance_generic_type_declares_parameters_not_keywords() {
    let source = "type Pair[in A, out B] {.importcpp: \"Pair\".} = object\n";
    let facts = run_clean(source);
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["Pair"]
    );
    assert_eq!(facts.types[0].visibility, Visibility::Private);
    assert!(facts.functions.is_empty());
    assert!(facts.calls.is_empty());

    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_nim::LANGUAGE.into())
        .unwrap();
    let tree = parser.parse(source, None).unwrap();
    let root = tree.root_node();
    assert_eq!(root.kind(), "source_file");
    fn children<'a>(node: tree_sitter::Node<'a>, kind: &str) -> Vec<tree_sitter::Node<'a>> {
        let mut cursor = node.walk();
        node.named_children(&mut cursor)
            .filter(|child| child.kind() == kind)
            .collect()
    }
    fn child<'a>(node: tree_sitter::Node<'a>, kind: &str) -> tree_sitter::Node<'a> {
        let owner = node.kind();
        children(node, kind)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("{owner} must have a {kind}"))
    }
    let generic_parameter_list = child(
        child(
            child(child(root, "type_section"), "type_declaration"),
            "type_symbol_declaration",
        ),
        "generic_parameter_list",
    );
    let found: Vec<_> = children(generic_parameter_list, "parameter_declaration")
        .into_iter()
        .flat_map(|parameter| children(parameter, "symbol_declaration_list"))
        .flat_map(|list| children(list, "symbol_declaration"))
        .map(|symbol| {
            let name = symbol
                .child_by_field_name("name")
                .expect("symbol_declaration must have a name field");
            assert_eq!(name.kind(), "identifier");
            name.utf8_text(source.as_bytes()).unwrap()
        })
        .collect();
    assert_eq!(found, ["A", "B"]);
    assert_rejected("type Pair[T, out] {.importcpp: \"Pair\".} = object\n");
}

#[test]
fn template_empty_statement_defaults_keep_declared_parameter() {
    for default_value in ["(;;)", "(;; discard)"] {
        let source = format!("template invoke(x: untyped = {default_value}) = x\n");
        let facts = run_clean(&source);
        assert_eq!(
            facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
            ["invoke"]
        );
        assert_eq!(
            facts.functions[0]
                .params
                .iter()
                .map(|p| p.name)
                .collect::<Vec<_>>(),
            ["x"]
        );
        assert_eq!(facts.functions[0].return_type, None);
        assert_eq!(facts.functions[0].sole_call, None);
        assert!(facts.calls.is_empty());
    }
    assert_rejected("template invoke(x: untyped = (;;;)) = x\n");
}

#[test]
fn member_targets_do_not_declare_locals() {
    let facts = run_clean(
        "type Point {.partial.} = object\n  x: int\n  y: int\nproc fill(p: var Point) =\n  let p.x = 1\n  var p.y: int = 2\n  var local = 1\n  inc local\n  echo p.x\n",
    );
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["Point"]
    );
    assert_eq!(
        facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
        ["fill"]
    );
    assert_eq!(facts.functions[0].params[0].name, "p");
    assert_eq!(
        facts.calls.iter().map(|c| c.callee).collect::<Vec<_>>(),
        ["inc", "echo"]
    );
    assert_eq!(
        facts
            .bindings
            .iter()
            .map(|b| (b.name, b.pos.line, b.last_write_line))
            .collect::<Vec<_>>(),
        [("local", 7, 8)]
    );
    assert_rejected(
        "type Point {.partial.} = object\n  x: int\nproc fill(p: var Point) =\n  let p. = 1\n",
    );
    assert_rejected(
        "type Point {.partial.} = object\n  x: int\nproc fill(p: var Point) =\n  var p.x =\n",
    );
}

#[test]
fn nested_member_target_is_not_a_declaration() {
    let prefix =
        "type B {.partial.} = object\n  c:int\ntype T {.partial.} = object\n  b:B\nvar a: T\n";
    let valid = format!("{prefix}a.b.c = 1\n");
    let facts = run_clean(&valid);
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["B", "T"]
    );
    for invalid in [
        "var a.b.c = 1\n",
        "var a.b.c: int = 1\n",
        "var a.b.c\n",
        "let value = (; var a.b.c; 0)\n",
    ] {
        let rejected = format!("{prefix}{invalid}");
        let input = FileInput {
            lang: Lang::Nim,
            path: "gap.nim",
            source: &rejected,
            role: CodeRole::Library,
        };
        let analysis = analyze(&mut Parsers::new(), &input, &NO_CUSTOM);
        assert!(!analysis.timed_out);
        let pos = analysis
            .parse_error
            .expect("nested member declaration fails analysis");
        let second_dot = prefix.len()
            + invalid
                .rfind('.')
                .expect("invalid declaration holds second dot");
        assert_eq!(
            pos.byte,
            u32::try_from(second_dot).expect("byte offset fits")
        );
        assert_eq!(
            pos.line,
            u32::try_from(rejected[..second_dot].lines().count()).expect("line fits")
        );
    }
}

#[test]
fn unquoted_keywords_are_not_binding_names() {
    fn assert_reserved_binding_rejected_at(source: &str) {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_nim::LANGUAGE.into())
            .unwrap();
        let tree = parser.parse(source, None).unwrap();
        let root = tree.root_node();
        assert!(!root.has_error(), "{}", root.to_sexp());
        let input = FileInput {
            lang: Lang::Nim,
            path: "gap.nim",
            source,
            role: CodeRole::Library,
        };
        let analysis = analyze(&mut Parsers::new(), &input, &NO_CUSTOM);
        assert!(!analysis.timed_out);
        let pos = analysis.parse_error.unwrap();
        assert_eq!(pos.byte, 4);
        assert_eq!(pos.line, 1);
    }
    for source in [
        "let else = 1\n",
        "let e_l_se = 1\n",
        "let type = 1\n",
        "let try = 1\n",
        "let except = 1\n",
        "let while = 1\n",
    ] {
        assert_reserved_binding_rejected_at(source);
    }
    for source in [
        "for type in [1]: discard\n",
        "for addr in [1]: discard\n",
        "for static in [1]: discard\n",
        "for t_y_p_e in [1]: discard\n",
    ] {
        run_clean(source);
    }
    assert_reserved_binding_rejected_at("for else in [1]: discard\n");
    for name in ["else", "e_l_se", "type", "try", "except", "while"] {
        run_clean(&format!("let `{name}` = 1\n"));
    }
    run_clean("proc check() =\n  let Else = 1\n");
    let facts = run_clean("proc check() =\n  var Else = 1\n");
    assert_eq!(
        facts.bindings.iter().map(|b| b.name).collect::<Vec<_>>(),
        ["Else"]
    );
    let facts = run_clean("echo client.else\n");
    assert_eq!(
        facts.calls.iter().map(|c| c.callee).collect::<Vec<_>>(),
        ["echo"]
    );
    let facts = run_clean("discard client.type[:int](1)\n");
    assert!(facts.calls.iter().any(|c| c.callee == "client.type"));
    run_clean(
        "proc check() =\n  let elsewhere = 1\n  let types = 2\n  let trying = 3\n  let exception = 4\n  let whilst = 5\n",
    );
    let facts = run_clean(
        "proc check() =\n  var elsewhere = 1\n  var types = 2\n  var trying = 3\n  var exception = 4\n  var whilst = 5\n",
    );
    assert_eq!(
        facts.bindings.iter().map(|b| b.name).collect::<Vec<_>>(),
        ["elsewhere", "types", "trying", "exception", "whilst"]
    );
    let facts = run_clean("proc score(a,b:int): int = (a div b) mod 2\n");
    assert_eq!(
        facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
        ["score"]
    );
    assert!(facts.calls.is_empty());
    let facts = run_clean("proc check() =\n  var picked = client.else + `type`\n");
    assert_eq!(
        facts.bindings.iter().map(|b| b.name).collect::<Vec<_>>(),
        ["picked"]
    );
    assert!(facts.calls.is_empty());
}

#[test]
fn unquoted_do_is_not_a_binding_or_callee() {
    fn assert_reserved_do_rejected_at(source: &str, byte: u32, line: u32) {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_nim::LANGUAGE.into())
            .unwrap();
        let tree = parser.parse(source, None).unwrap();
        let root = tree.root_node();
        assert!(!root.has_error(), "{}", root.to_sexp());
        let input = FileInput {
            lang: Lang::Nim,
            path: "gap.nim",
            source,
            role: CodeRole::Library,
        };
        let analysis = analyze(&mut Parsers::new(), &input, &NO_CUSTOM);
        assert!(!analysis.timed_out);
        let pos = analysis.parse_error.unwrap();
        assert_eq!(pos.byte, byte);
        assert_eq!(pos.line, line);
    }
    assert_reserved_do_rejected_at("let do = 1\n", 4, 1);
    assert_reserved_do_rejected_at("do()\n", 0, 1);
    assert_reserved_do_rejected_at("let d_O = 1\n", 4, 1);
    let facts = run_clean("let `do` = 1\nsend do (v: int):\n  echo v\n");
    assert_eq!(
        facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
        [""]
    );
    assert_eq!(facts.functions[0].params[0].name, "v");
    assert_eq!(
        facts.calls.iter().map(|c| c.callee).collect::<Vec<_>>(),
        ["send", "echo"]
    );
    let facts = run_clean(
        "type T = object\n  `do`: int\nproc touch(p: var T) =\n  p.do = 1\n  echo p.do\n",
    );
    assert_eq!(
        facts.types.iter().map(|ty| ty.name).collect::<Vec<_>>(),
        ["T"]
    );
    assert_eq!(
        facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
        ["touch"]
    );
    assert_eq!(
        facts.calls.iter().map(|c| c.callee).collect::<Vec<_>>(),
        ["echo"]
    );
    let facts = run_clean(
        "proc show() =\n  var doStuff = 1\n  var Do = 2\n  echo doStuff\n  echo DO\n  echo D_O\n",
    );
    assert_eq!(
        facts.bindings.iter().map(|b| b.name).collect::<Vec<_>>(),
        ["doStuff", "Do"]
    );
    assert_eq!(
        facts.calls.iter().map(|c| c.callee).collect::<Vec<_>>(),
        ["echo", "echo", "echo"]
    );
    let facts = run_clean(
        "type Point = object\nproc `do`[T](p: Point; n:T): T = n\nlet p=Point()\ndiscard p.do[:int](1)\n",
    );
    assert!(facts.calls.iter().any(|c| c.callee == "p.do"));
}

#[test]
fn bounded_escapes_allow_terminal_shortening_and_full_width_suffixes() {
    let facts = run_clean(
        r#"let short_u = "\u2"
let short_u_upper = "\U20"
let short_x = "\x4"
let short_x_upper = "\X4"
let full_u_suffix = "\u20ACa"
let full_x_suffix = "\X41b"
let braced_max = "\u{10ffff}"
let braced_padded_suffix = "\U{000041}z"
let decimal_padded_suffix = "\000255a"
let decimal_full_suffix = "\255b"
let mark = '\x4'
let letter = '\x41'
let long_upper_escape = "\U00110000"
proc after*() = discard
"#,
    );
    assert_eq!(
        facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
        ["after"]
    );
    assert!(facts.functions[0].exported());
}

#[test]
fn unbounded_or_misplaced_escapes_are_rejected_in_strings_and_chars() {
    for source in [
        r#"let bad = "\u20z""#,
        r#"let bad = "\U20z""#,
        r#"let bad = "\x4z""#,
        r#"let bad = "\X4z""#,
        r#"let bad = "\u""#,
        r#"let bad = "\x""#,
        r#"let bad = "\u{}""#,
        r#"let bad = "\u{zz}""#,
        r#"let bad = "\u{41x}""#,
        r#"let bad = '\u20AC'"#,
        r#"let bad = '\u{41}'"#,
    ] {
        assert_rejected(source);
    }
}

#[test]
fn out_of_range_escapes_parse_raw_but_fail_analysis_at_the_backslash() {
    for source in [
        r#"let bad = "\u{110000}""#,
        r#"let bad = "\U{00110000}""#,
        r#"let bad = "\u{DEADBEEF}""#,
        r#"let bad = "\256""#,
        r#"let bad = "\000256""#,
        r#"let bad = "\2552""#,
        r#"let bad = '\256'"#,
    ] {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_nim::LANGUAGE.into())
            .unwrap();
        let tree = parser.parse(source, None).unwrap();
        let root = tree.root_node();
        assert!(!root.has_error(), "{source}: {}", root.to_sexp());
        let input = FileInput {
            lang: Lang::Nim,
            path: "gap.nim",
            source,
            role: CodeRole::Library,
        };
        let analysis = analyze(&mut Parsers::new(), &input, &NO_CUSTOM);
        assert!(!analysis.timed_out, "{source}");
        let pos = analysis
            .parse_error
            .expect("out-of-range escape fails analysis");
        let slash = source.find('\\').expect("source holds its escape");
        assert_eq!(
            pos.byte,
            u32::try_from(slash).expect("byte offset fits"),
            "{source}"
        );
        assert_eq!(
            pos.line,
            u32::try_from(source[..slash].matches('\n').count() + 1).expect("line fits"),
            "{source}"
        );
    }
    let facts = run_clean(r#"let raw = r"\u{110000} \256 \x""#);
    assert!(facts.functions.is_empty());
}
#[test]
fn while_try_if_and_case_conditions_keep_outer_body() {
    fn direct<'a>(node: tree_sitter::Node<'a>, kind: &str) -> tree_sitter::Node<'a> {
        let mut cursor = node.walk();
        node.named_children(&mut cursor)
            .find(|child| child.kind() == kind)
            .unwrap_or_else(|| panic!("{} must have a direct {kind} child", node.kind()))
    }
    fn assert_analyze_rejected(source: &str) {
        let input = FileInput {
            lang: Lang::Nim,
            path: "gap.nim",
            source,
            role: CodeRole::Library,
        };
        let analysis = analyze(&mut Parsers::new(), &input, &NO_CUSTOM);
        assert!(!analysis.timed_out, "{source}");
        assert!(
            analysis.parse_error.is_some(),
            "missing try handler must fail real analysis: {source}"
        );
    }
    fn check(source: &str, condition_kind: &str, echo_line: u32) {
        let facts = run_clean(source);
        assert_eq!(
            facts.functions.iter().map(|f| f.name).collect::<Vec<_>>(),
            ["loop"]
        );
        assert_eq!(
            facts.calls.iter().map(|c| c.callee).collect::<Vec<_>>(),
            ["echo"]
        );
        assert_eq!(facts.calls[0].pos.line, echo_line);
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_nim::LANGUAGE.into())
            .unwrap();
        let tree = parser.parse(source, None).unwrap();
        let root = tree.root_node();
        assert!(!root.has_error());
        let proc_body = direct(root, "proc_declaration")
            .child_by_field_name("body")
            .expect("proc_declaration must have a body field");
        let while_node = direct(proc_body, "while");
        let condition = while_node
            .child_by_field_name("condition")
            .expect("while must have a condition field");
        let body = while_node
            .child_by_field_name("body")
            .expect("while must have a body field");
        assert_eq!(condition.kind(), condition_kind);
        assert!(body.named_child_count() > 0, "while body must be nonempty");
        let mut cursor = while_node.walk();
        assert!(
            while_node.children(&mut cursor).any(|child| {
                child.kind() == ":"
                    && condition.end_byte() <= child.start_byte()
                    && child.end_byte() <= body.start_byte()
            }),
            "while body must follow its separator colon"
        );
        let break_node = direct(body, "break_statement");
        assert!(
            body.start_byte() <= break_node.start_byte()
                && break_node.end_byte() <= body.end_byte(),
            "break_statement must lie inside the while body field"
        );
        assert!(
            condition.end_byte() <= body.start_byte(),
            "{condition_kind} condition {}..{} must end before the while body {}..{}",
            condition.start_byte(),
            condition.end_byte(),
            body.start_byte(),
            body.end_byte()
        );
        if condition_kind == "try" {
            let try_body = condition
                .child_by_field_name("body")
                .expect("try condition must have a body field");
            let except_body = direct(condition, "except_branch")
                .child_by_field_name("consequence")
                .expect("except_branch must have a consequence field");
            assert!(
                try_body.end_byte() <= except_body.start_byte(),
                "try body must end before the except consequence begins"
            );
            for (label, node) in [("try body", try_body), ("except consequence", except_body)] {
                assert!(
                    node.start_byte() >= condition.start_byte()
                        && node.end_byte() <= condition.end_byte()
                        && node.end_byte() <= body.start_byte(),
                    "{label} {}..{} must stay inside the try condition and before the while body",
                    node.start_byte(),
                    node.end_byte()
                );
            }
        }
    }
    check(
        "proc loop() =\n  while try:\n    false\n  except CatchableError:\n    false\n  :\n    break\n  echo \"finished\"\n",
        "try",
        8,
    );
    check(
        "proc loop() =\n  while if true:\n    false\n  else:\n    true\n  : break\n  echo \"finished\"\n",
        "if",
        7,
    );
    check(
        "proc loop() =\n  while case 1\n  of 0: true\n  else: false\n  : break\n  echo \"finished\"\n",
        "case",
        6,
    );
    check(
        "proc loop() =\n  while block: false\n  : break\n  echo \"finished\"\n",
        "block",
        4,
    );
    assert_rejected("while try:\n  true\nexcept:\n  false\nbreak\n");
    assert_analyze_rejected("while try:\n  false\n: discard\n");
    assert_rejected("while true:");
}
