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
