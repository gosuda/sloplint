//! Valid PowerShell that stock tree-sitter-powershell 0.26.4 reports as a syntax error.
//!
//! The sources are slices of real scripts (named per constant) or the shape one of them
//! uses. The vendored grammar in `vendor/tree-sitter-powershell` must parse each one with
//! no error node, must still reject invalid text, and must keep the node shapes the
//! adapter reads.

use std::sync::LazyLock;

use sloplint_core::facts::{ArgShape, Call, Visibility};
use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

pub(super) fn run<'s>(source: &'s str) -> Analysis<'s> {
    let input = FileInput {
        lang: Lang::PowerShell,
        path: "gap.ps1",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

fn assert_raw_clean(source: &str) -> tree_sitter::Tree {
    let language: tree_sitter::Language = tree_sitter_powershell::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language)
        .expect("powershell language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    assert!(
        !root.has_error() && !root.to_sexp().contains("MISSING"),
        "raw tree must be error-free, sexp: {}",
        root.to_sexp()
    );
    tree
}

pub(super) fn run_clean<'s>(source: &'s str) -> Analysis<'s> {
    assert_raw_clean(source);
    let analysis = run(source);
    assert!(
        analysis.parse_error.is_none(),
        "must parse cleanly, first error at {:?} in:\n{source}",
        analysis.parse_error
    );
    analysis
}

pub(super) fn call<'a, 's>(analysis: &'a Analysis<'s>, callee: &str) -> &'a Call<'s> {
    analysis
        .facts
        .calls
        .iter()
        .find(|c| c.callee == callee)
        .unwrap_or_else(|| {
            panic!(
                "no call to {callee}; calls are {:?}",
                analysis
                    .facts
                    .calls
                    .iter()
                    .map(|c| c.callee)
                    .collect::<Vec<_>>()
            )
        })
}

pub(super) fn str_len(arg: &sloplint_core::facts::Arg<'_>) -> Option<u32> {
    match arg.shape {
        ArgShape::Str { longest_static } => Some(longest_static),
        _ => None,
    }
}

pub(super) fn len(text: &str) -> u32 {
    u32::try_from(text.chars().count()).expect("test literal fits in u32")
}

/// ps-parser 1.1.0 `script.ps1`, verbatim: a param block, then named blocks at file level.
const PS_PARSER_SCRIPT: &str = "[CmdletBinding(DefaultParameterSetName = \"Path\", HelpURI = \"https://go.microsoft.com/fwlink/?LinkId=517145\")]
param(
\t[Parameter(ParameterSetName=\"Path\", Position = 0)]
\t[System.String[]]
\t$Path


)

begin
{
\t# Construct the strongly-typed crypto object
}

process
{
\tWrite-output elo
}
";

/// cilium/ebpf v0.22.0 `scripts/windows/Setup.ps1`, first 14 lines.
const CILIUM_SETUP: &str = "# Configure a fresh installation of Windows via SSH.

param (
  [switch] $RunOnce = $false
)

if ($RunOnce) {
  # Visual Studio really doesn't seem to like being installed via SSH, so
  # we invoke from a RunOnce script.
  Invoke-WebRequest 'https://raw.githubusercontent.com/microsoft/ebpf-for-windows/main/scripts/Setup-DevEnv.ps1' -OutFile $env:TEMP\\Setup-DevEnv.ps1
  &\"$env:TEMP\\Setup-DevEnv.ps1\"

  # sshd needs to be restarted to pick up new environment variables.
  Restart-Service sshd
}
";

/// google/osv-scalibr `build_protos.ps1`, the protoc lines.
const OSV_PROTOS: &str = "protoc -I=binary --go_out=binary/proto binary/proto/*.proto
Move-Item binary/proto/github.com/google/osv-scalibr/binary/proto/* binary/proto/
Remove-Item -Recurse -Force binary/proto/github.com, binary/proto/vulnerability.proto
";

/// rust-librocksdb-sys `build_tools/run_ci_db_test.ps1`, the gtest runner block.
const ROCKSDB_RUNNER: &str = "# Invoke a test with a filter and redirect all output
$InvokeTestCase = {
    param($exe, $test, $log);
    &$exe --gtest_filter=$test > $log 2>&1
}
";

/// googleapis/enterprise-certificate-proxy `build/scripts/windows_amd64.ps1`.
const ECP_BUILD: &str =
    "go build -buildmode=c-shared -o .\\build\\bin\\windows_amd64\\libecp.dll .\\cshared\\main.go
go build -buildmode=c-archive -o .\\build\\bin\\windows_amd64\\libecp.lib .\\cshared\\main.go
";

/// bun `sign-windows-artifacts.ps1`, `bootstrap.ps1`, and `install.ps1` argument shapes.
const BUN_ARGS: &str = "function Sign($ZipName, $extractDir, $headersTar, $stage, $RegistryKey, $BunBin) {
    & cmake -E tar cfv $ZipName --format=zip $extractDir
    & tar -xzf $headersTar -C $stage --strip-components=1
    New-ItemProperty -Path $RegistryKey -Name \"DisplayIcon\" -Value $BunBin\\bun.exe -PropertyType String -Force | Out-Null
}
";

/// node `pgo.ps1`: multiplier suffix in capitals.
const NODE_PGO: &str = "$totalSize = ($profrawFiles | Measure-Object -Property Length -Sum).Sum
$totalSizeMB = [math]::Round($totalSize / 1MB, 1)
";

/// oak-powershell lexer fixture `basic.ps1`: bare-word list with a space and a chained constructor.
const OAK_BASIC: &str =
    "Get-ChildItem -Path . -Recurse -Filter \"*.ps1\" | Select-Object Name, Length

class Dog : Animal {
    Dog([string]$name) : base($name) {}

    [void] Speak() {
        Write-Host \"Woof\"
    }
}
";

/// btcrs `profile-windows.ps1`: option values that are comma lists.
const NVIDIA_SMI: &str = "$gpuLine = (nvidia-smi --query-gpu=utilization.gpu,utilization.memory,memory.used --format=csv,noheader,nounits 2>$null | Select-Object -First 1)
";

/// Switch over a quoted regex that ends in a group, the shape of a command dispatcher.
const REGEX_SWITCH: &str = "switch -regex ($Command) {
    \"^(activate|deactivate)$\" { Write-Output \"toggle\" }
    default { Write-Output \"other\" }
}
";

#[test]
fn named_blocks_follow_a_param_block_at_file_level() {
    let analysis = run_clean(PS_PARSER_SCRIPT);
    let write = call(&analysis, "Write-output");
    assert_eq!(
        write.args.len(),
        1,
        "one bare word argument: {:?}",
        write.args
    );
    assert_eq!(
        str_len(&write.args[0]),
        Some(len("elo")),
        "the word `elo` is a string arg"
    );
    let same_line = run_clean("begin { $x = 1 }\nprocess { Write-Output $_ }\nend { $x }\n");
    assert_eq!(
        call(&same_line, "Write-Output").args.len(),
        1,
        "a named block with the brace on the same line parses at file level too"
    );
}

#[test]
fn a_script_of_only_a_param_block_or_only_a_comment_is_valid() {
    run_clean("param([string] $Name)\n");
    run_clean("# Nothing to do here.\n");
}

#[test]
fn param_blocks_follow_leading_using_statements() {
    let source = "using namespace System.IO\nparam([string]$A=\"x\", [Alias(\"y\")] [string]$B)\nfunction Get-Thing { Write-Output $B }\n";
    let analysis = run_clean(source);
    assert_eq!(analysis.facts.functions[0].name, "Get-Thing");
    assert_eq!(call(&analysis, "Write-Output").args.len(), 1);
    assert!(analysis.facts.imports.is_empty());
    let source = "using module .\\Example.psm1\nusing module 'Az.Storage'\nusing module Az.Accounts\n[CmdletBinding(PositionalBinding=$false)]\nparam\n([string]$A = \"x\", [Alias(\"Name\")][string]$B)\nWrite-Output $A\n";
    let analysis = run_clean(source);
    let imports: Vec<_> = analysis
        .facts
        .imports
        .iter()
        .map(|import| (import.module.as_ref(), import.external_root))
        .collect();
    assert_eq!(
        imports,
        [
            (".\\Example.psm1", None),
            ("Az.Storage", Some("Az.Storage")),
            ("Az.Accounts", Some("Az.Accounts"))
        ]
    );
    let calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
    assert_eq!(calls, ["Write-Output"]);
}

#[test]
fn using_paths_preserve_literal_dollars_and_continued_names() {
    let source = "using module '$PSScriptRoot\\Lib.psm1'\nusing module `\n  Az.Storage\nusing namespace <# dotnet #> System.IO\nparam($Name)\nUsing-Tools $Name";
    let analysis = run_clean(source);
    let imports: Vec<_> = analysis
        .facts
        .imports
        .iter()
        .map(|import| (import.module.as_ref(), import.external_root))
        .collect();
    assert_eq!(
        imports,
        [
            ("$PSScriptRoot\\Lib.psm1", None),
            ("Az.Storage", Some("Az.Storage"))
        ]
    );
    assert_eq!(call(&analysis, "Using-Tools").args.len(), 1);
}

#[test]
fn versioned_using_modules_only_count_the_module_name() {
    let analysis = run_clean(
        "using module @{RequiredVersion='1.0'; modulename='Tools.Pack'}\nusing module @{ModuleName='Az.Storage';ModuleVersion='2.0'}\nparam($n)\nWrite-Output $n",
    );
    let roots: Vec<_> = analysis
        .facts
        .imports
        .iter()
        .filter_map(|import| import.external_root)
        .collect();
    assert_eq!(roots, ["Tools.Pack", "Az.Storage"]);
    assert_eq!(call(&analysis, "Write-Output").args.len(), 1);
}

#[test]
fn using_directives_cannot_take_a_parameter_as_their_target() {
    for source in [
        "using namespace\nparam($x)",
        "using namespace System.IO\nparam([string]$A=\"x\", [Alias(\"y\") [string]$B)\n",
        "using module Tools | Get-Item\nparam($x)",
        "Write-Output first\nusing module .\\Something.psm1",
        "using module $choice\nparam($x)",
        "using module \n@{ModuleName='Skipped';ModuleVersion='1.0'}\nWrite-Output $x",
        "using module @{}\nparam($x)",
    ] {
        assert_rejected(source);
    }
}

#[test]
fn an_argument_may_start_with_a_variable_and_continue_as_a_path() {
    let analysis = run_clean(CILIUM_SETUP);
    let web = call(&analysis, "Invoke-WebRequest");
    assert_eq!(web.args.len(), 3, "the path remains one word argument");
    assert!(
        matches!(web.args[2].shape, ArgShape::Concat { longest_static: 17 }),
        "the environment variable does not count toward the literal suffix: {:?}",
        web.args
    );
    let restart = call(&analysis, "Restart-Service");
    assert_eq!(
        restart.args.iter().filter_map(str_len).collect::<Vec<_>>(),
        vec![len("sshd")],
        "the control argument keeps its word shape"
    );
    let bun = run_clean(BUN_ARGS);
    let item = call(&bun, "New-ItemProperty");
    assert_eq!(item.args.len(), 9, "the path remains one word argument");
    assert!(
        matches!(item.args[5].shape, ArgShape::Concat { longest_static: 8 }),
        "the root variable does not count toward the literal suffix: {:?}",
        item.args
    );
}

#[test]
fn invoked_receivers_keep_method_arguments_out_of_the_command() {
    for (name, arity) in [
        ("$obj.Load()", 0),
        ("$obj.Load(1)", 1),
        ("$obj.Load(1,2)", 2),
    ] {
        let source = format!("& {name} $value");
        let analysis = run_clean(&source);
        assert_eq!(call(&analysis, name).args.len(), 1, "{source}");
        assert_eq!(call(&analysis, "$obj.Load").args.len(), arity, "{source}");
        assert_eq!(analysis.facts.dynamic_symbols.len(), 1, "{source}");
    }
    let source = "& $obj[0].Load(1) $value";
    let analysis = run_clean(source);
    assert_eq!(call(&analysis, "$obj[0].Load(1)").args.len(), 1);
    assert_eq!(call(&analysis, "$obj[0].Load").args.len(), 1);
    for path in ["$base/child.ps1", "$base\\child.ps1"] {
        let source = format!(". {path} $arg");
        let analysis = run_clean(&source);
        assert_eq!(analysis.facts.calls.len(), 1);
        assert_eq!(call(&analysis, path).args.len(), 1);
    }
    assert_rejected("& $obj.Load(1 $x");
}

#[test]
fn invocation_operators_expand_words_but_bare_command_names_are_literal() {
    for name in [
        "Read-Value${suffix}",
        "Read-Value$part",
        "Read-Value$(Get-Suffix)",
        "Read-Value$($(Get-Suffix))",
    ] {
        let source = format!("{name} $arg");
        let literal = run_clean(&source);
        assert_eq!(literal.facts.calls.len(), 1, "{source}");
        assert_eq!(call(&literal, name).args.len(), 1);
        assert!(literal.facts.dynamic_symbols.is_empty());
        for operator in ["&", "."] {
            let source = format!("{operator} {name} $arg");
            let computed = run_clean(&source);
            let invocation = call(&computed, name);
            assert!(!invocation.is_simple_path, "{source}");
            assert_eq!(invocation.callee_root, None);
            assert_eq!(invocation.args.len(), 1);
            assert_eq!(computed.facts.dynamic_symbols.len(), 1, "{source}");
            if name.contains("Get-Suffix") {
                assert!(call(&computed, "Get-Suffix").args.is_empty());
            }
        }
    }
    let quoted = run_clean(r#"& "Read-Value$(Get-Suffix)" $arg"#);
    assert_eq!(quoted.facts.dynamic_symbols.len(), 1);
    assert!(call(&quoted, "Get-Suffix").args.is_empty());
    for source in [
        r#"& "Read-Value" $arg"#,
        "& Read-Value`$literal $arg",
        "& Read-Value$ $arg",
    ] {
        assert!(
            run_clean(source).facts.dynamic_symbols.is_empty(),
            "{source}"
        );
    }
    assert_rejected("& Read-Value${part $arg");
    assert_rejected("Read-Value$(Get-Label");
}

#[test]
fn assignments_bind_each_local_name_without_claiming_receiver_writes() {
    for (targets, expected) in [
        ("$left, $right", &["left", "right"][..]),
        ("$bag[0], $count", &["count"][..]),
        ("[int]$left, [string]$right", &["left", "right"][..]),
        ("$bag.Name, $items[1]", &[][..]),
        ("$script:shared, $localValue", &["localValue"][..]),
    ] {
        let source = format!("function Read-Pair {{ {targets} = Get-Values }}");
        let analysis = run_clean(&source);
        let bindings: Vec<_> = analysis.facts.bindings.iter().map(|b| b.name).collect();
        assert_eq!(bindings, expected, "{source}");
        assert!(!call(&analysis, "Get-Values").initializes_binding);
    }
    let source = "function Count { [int]$total = Get-Count; $total += 1; Write-Output $total }";
    let analysis = run_clean(source);
    assert!(call(&analysis, "Get-Count").initializes_binding);
    let [binding] = analysis.facts.bindings.as_slice() else {
        panic!("{source}")
    };
    assert_eq!(binding.name, "total");
    assert_eq!(
        binding.pos.byte as usize,
        source.find("$total").expect("declaration")
    );
}

#[test]
fn indexed_and_grouped_receivers_stay_one_argument() {
    for arg in [
        "$items[0,-1]",
        "$items[$i % $items.Count].Name",
        "$items[$i + $j].Name",
    ] {
        let source = format!("Show-Item {arg} -Mode text");
        let analysis = run_clean(&source);
        assert_eq!(call(&analysis, "Show-Item").args.len(), 3, "{source}");
    }
    for suffix in [".Count", ".Name[0]", ".ToString()", ".ToString().Trim()"] {
        let source = format!("Show-Item($x){suffix} | Write-Result");
        let analysis = run_clean(&source);
        assert_eq!(call(&analysis, "Show-Item").args.len(), 1, "{source}");
        assert_eq!(call(&analysis, "Write-Result").args.len(), 1, "{source}");
        if suffix.ends_with("()") {
            assert!(call(&analysis, "($x).ToString").args.is_empty());
        }
    }
    assert_rejected("Show-Item $items[$i + ]");
    assert_rejected("Show-Item($x).Method(");
}

#[test]
fn scoped_parameter_text_does_not_add_a_positional_value() {
    for source in [
        "Get-Item -Tag$env:Example -Mode ok",
        "Get-Item -Tag$script:Name.extra -Mode ok",
        "Get-Item -Tag$env:Example,other -Mode ok",
    ] {
        let analysis = run_clean(source);
        assert_eq!(call(&analysis, "Get-Item").args.len(), 3, "{source}");
    }
    let analysis = run_clean("Show-Item -n$script:$(Read-Value)");
    assert_eq!(call(&analysis, "Show-Item").args.len(), 1);
    assert!(call(&analysis, "Read-Value").args.is_empty());
    let block = run_clean("Show-Item -n${value}");
    assert_eq!(call(&block, "Show-Item").args.len(), 2);
    assert_rejected("Write-Host -p$env:");
}

#[test]
fn numeric_suffixes_and_unary_expressions_do_not_synthesize_calls() {
    for source in [
        "1u-1u",
        "1. + [int]2u",
        "1u..5u",
        "1u,2u",
        "$x = 0x",
        "(0X)",
        "@{a=0x2auL}",
        "1 + 2UL",
        "1e3u",
        "0b101U",
        "-isplit $value",
        "-csplit $value",
    ] {
        assert!(run_clean(source).facts.calls.is_empty(), "{source}");
    }
    let analysis = run_clean("0xBEuy, 0xEFuy | Write-Output");
    assert_eq!(analysis.facts.calls.len(), 1);
    assert_eq!(call(&analysis, "Write-Output").args.len(), 1);
    for expression in ["$values.\n ForEach{ $_ }", "0xBEuy, 0xEFuy"] {
        let analysis = run_clean(expression);
        assert!(
            !analysis
                .facts
                .calls
                .iter()
                .any(|c| c.callee == "ForEach" || c.callee.starts_with("0x"))
        );
    }
    assert_rejected("7-zip -h");
    assert_rejected("-isplit");
}

#[test]
fn conditional_access_and_automatic_variables_preserve_the_receiver() {
    let source = "${v}?.ToString()";
    let analysis = run_clean(source);
    let invocation = call(&analysis, "${v}?.ToString");
    assert_eq!(invocation.callee_root, Some("v"));
    assert!(invocation.args.is_empty());
    for expression in ["${v}?[0]", "$???$false", "$flag? ? 1 : 2", "($x)?5:8"] {
        assert!(run_clean(expression).facts.calls.is_empty(), "{expression}");
    }
    assert_rejected("${v}?.");
    assert_rejected("${v}?[");
    assert_rejected("($x) ? 1 :");
}

#[test]
fn native_declaration_headers_keep_their_own_names() {
    let source = "enum Color : byte { Blue; Red }\nenum Mode : System.UInt32 { Read; Write }\nfunction Get-`u{41}($x) { $x }\n";
    let analysis = run_clean(source);
    let names: Vec<_> = analysis.facts.types.iter().map(|ty| ty.name).collect();
    assert_eq!(names, ["Color", "Mode"]);
    assert_eq!(analysis.facts.functions[0].name, "Get-`u{41}");
    assert!(analysis.facts.calls.is_empty());
    let analysis = run_clean("Write-Host ${x`u{41}}");
    assert_eq!(analysis.facts.calls.len(), 1);
    assert_eq!(call(&analysis, "Write-Host").args.len(), 1);
    assert_rejected("Write-Host ${x`u{}}");
    assert_rejected("enum Broken : { Missing }");
    assert_rejected("function Foo`u{XYZ} { }");
}

#[test]
fn qualified_types_and_post_type_attributes_keep_bindings() {
    for target in [
        "[A()] [string] [B()]$x",
        "[ValidateNotNull()] [string] [ValidateNotNull()]$x",
        "[int, System.Runtime]$x",
        "[System.Collections.Generic.List[string], System.Collections]$x",
    ] {
        let source = format!("{target} = Read-Value");
        let analysis = run_clean(&source);
        assert!(
            call(&analysis, "Read-Value").initializes_binding,
            "{source}"
        );
        assert_eq!(analysis.facts.calls.len(), 1);
    }
    for target in ["[string]$row.Name", "[int]$items[0]", "[int]$x, $y"] {
        let source = format!("{target} = Read-Value");
        let analysis = run_clean(&source);
        assert!(
            !call(&analysis, "Read-Value").initializes_binding,
            "{source}"
        );
    }
    assert_rejected("[A()]$thing[0] = Read-Value");
    assert_rejected("[string,]$x = 0");
    assert_rejected("[A()] [string] [B()] = 42");
}

#[test]
fn cleanup_blocks_and_grouped_background_pipelines_keep_their_commands() {
    let source = "function Select-Value { process { Read-Value $_ } clean { Write-Report 1 } }";
    let analysis = run_clean(source);
    let calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
    assert_eq!(calls, ["Read-Value", "Write-Report"]);
    assert_eq!(
        call(&run_clean("Clean-Item 'target'"), "Clean-Item")
            .args
            .len(),
        1
    );
    let grouped = run_clean("(Get-Value &) | Out-String");
    assert!(call(&grouped, "Get-Value").args.is_empty());
    assert_eq!(call(&grouped, "Out-String").args.len(), 1);
    for head in ["clean$var", "process$value", "Do-Thing${x}"] {
        let source = format!("{head} $argument");
        let analysis = run_clean(&source);
        assert_eq!(analysis.facts.calls.len(), 1);
        assert_eq!(call(&analysis, head).args.len(), 1);
    }
    assert_rejected("function F { clean {} clean {} }");
    assert_rejected("(Get-Value &&)");
}

#[test]
fn command_words_do_not_leak_into_expressions() {
    for (source, count) in [
        ("Write-Item -Name [a-z] -Tag ok", 4),
        ("Write-Item -Name -123-456-789", 2),
        ("Write-Item + | Out-String", 1),
        ("Write-Item [a-z]*.md", 1),
    ] {
        let analysis = run_clean(source);
        assert_eq!(call(&analysis, "Write-Item").args.len(), count, "{source}");
    }
    let analysis = run_clean("$x = += \"abc\"");
    assert_eq!(call(&analysis, "+=").args.len(), 1);
    assert_rejected("1 +");
    assert_rejected("[a-z]$x");
}

#[test]
fn numeric_ranges_never_become_tool_invocations() {
    for range in ["1..3", "0x1..0x03", "1KB..2MB"] {
        let source = format!("foreach ($i in {range}) {{ Write-Item $i }}");
        let analysis = run_clean(&source);
        let calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
        assert_eq!(calls, ["Write-Item"], "{source}");
    }
    for head in ["7z", "2to3", "-0xbeta"] {
        let source = format!("{head} $value");
        let analysis = run_clean(&source);
        assert_eq!(call(&analysis, head).args.len(), 1);
    }
    assert_rejected("-&");
    assert_rejected("1.2.");
}

#[test]
fn inline_argument_starts_after_the_command_colon() {
    let analysis = run_clean("-Tag:one -Mode t");
    let command = call(&analysis, "-Tag:");
    assert_eq!(command.args.len(), 3);
    assert_eq!(str_len(&command.args[0]), Some(3));
    let analysis = run_clean("-x:$(Read-Value)");
    assert_eq!(call(&analysis, "-x:").args.len(), 1);
    assert!(call(&analysis, "Read-Value").args.is_empty());
}

#[test]
fn word_quotes_and_here_strings_keep_their_literal_text() {
    for (source, shape) in [
        ("Write-Output \"\"", ArgShape::Str { longest_static: 0 }),
        (
            "Write-Output @\"\n\"@",
            ArgShape::Concat { longest_static: 0 },
        ),
        (
            "Write-Output @'\nabc\n\n'@",
            ArgShape::Str { longest_static: 4 },
        ),
        (
            "Write-Output ab“${x}”c",
            ArgShape::Concat { longest_static: 2 },
        ),
        (
            "Write-Output $r/‘abc’’def’“$id”",
            ArgShape::Concat { longest_static: 8 },
        ),
        (
            "Write-Output @‘\n$name\n’@",
            ArgShape::Str { longest_static: 5 },
        ),
        (
            "Write-Output @“\n\"\"\n”@",
            ArgShape::Concat { longest_static: 2 },
        ),
    ] {
        let analysis = run_clean(source);
        let [arg] = call(&analysis, "Write-Output").args.as_slice() else {
            panic!("{source}")
        };
        assert_eq!(arg.shape, shape, "{source}");
    }
    assert_rejected("@“\nabc\n  ”@");
}

#[test]
fn dash_command_heads_do_not_replace_unary_operators() {
    for head in ["-Label", "-notable", "-9lives", "-3.4kg"] {
        let source = format!("Write-Output -Kind plain\n  {head} $value\n");
        let facts = run_clean(&source);
        assert_eq!(call(&facts, "Write-Output").args.len(), 2);
        assert_eq!(call(&facts, head).args.len(), 1);
    }
    for expression in [
        "-not $ready -and $next",
        "-bnot 1",
        "-join $names",
        "-2MB",
        "-1.2e-7",
    ] {
        let facts = run_clean(expression).facts;
        assert!(facts.calls.is_empty(), "{expression}");
    }
    assert_rejected("-not");
    assert_rejected("-bnot");
}

#[test]
fn attached_words_do_not_steal_parameters_or_nested_commands() {
    for (source, arity) in [
        ("Show-Item -p$label -Mode plain", 3),
        ("Show-Item -p$label.ext -Mode plain", 4),
        ("Show-Item --path$name -Mode plain", 3),
        ("Show-Item -#value,one -Mode plain", 3),
        ("Show-Item 1,2\"seconds\" -Name ok", 3),
        ("Show-Item 1,\"two\"3", 2),
        ("Show-Item 1,\"foo\"3,4", 2),
        ("Show-Item -o$x.y,x", 2),
        ("Show-Item -3/4 -10seconds", 2),
    ] {
        let analysis = run_clean(source);
        assert_eq!(call(&analysis, "Show-Item").args.len(), arity, "{source}");
    }
    let analysis = run_clean("Show-Item --file$(Get-Value) next");
    let args = &call(&analysis, "Show-Item").args;
    assert_eq!(args.len(), 2);
    assert_eq!(args[0].shape, ArgShape::Concat { longest_static: 6 });
    assert_eq!(call(&analysis, "Get-Value").args.len(), 0);
    assert_rejected("Show-Item 1,2\"unfinished");
    assert_rejected("Show-Item -Name value.Method()");
}

#[test]
fn unicode_quote_boundaries_keep_variable_spans_and_module_names() {
    for (source, shape) in [
        (
            "Write-Output “abc界${name}pq”",
            ArgShape::Concat { longest_static: 4 },
        ),
        ("Write-Output ‘$name’", ArgShape::Str { longest_static: 5 }),
        ("Write-Output “a””b”", ArgShape::Str { longest_static: 3 }),
        ("Write-Output ‘a’’b’", ArgShape::Str { longest_static: 3 }),
        ("Write-Output \"text“", ArgShape::Str { longest_static: 4 }),
    ] {
        let analysis = run_clean(source);
        let [arg] = call(&analysis, "Write-Output").args.as_slice() else {
            panic!("{source}")
        };
        assert_eq!(arg.shape, shape, "{source}");
    }
    let analysis = run_clean("Import-Module ‘Book.Tools’\nImport-Module “Clock.Tools”\n");
    let names: Vec<_> = analysis
        .facts
        .imports
        .iter()
        .filter_map(|i| i.external_root)
        .collect();
    assert_eq!(names, ["Book.Tools", "Clock.Tools"]);
    assert_rejected("$label = “open");
}

#[test]
fn doubled_interpolation_quotes_keep_only_the_nested_call() {
    let analysis = run_clean(r#"Trace "$(if ($x) { ""$(Read-Value)..."" } else { ""none"" })""#);
    assert_eq!(call(&analysis, "Trace").args.len(), 1);
    assert_eq!(call(&analysis, "Read-Value").args.len(), 0);
    let nested = run_clean(r#"Trace "$(Write-Item ""$x"")""#);
    assert_eq!(
        call(&nested, "Write-Item").args[0].shape,
        ArgShape::Concat { longest_static: 0 }
    );
    assert_rejected(r#"Trace "$(if ($x) { ""$($x)... })""#);
    for source in [
        r#"Trace "$(Write-Item ""value"")""#,
        r#"Trace "$(Write-Item `"value`")""#,
        r#"Trace "$(Write-Item `"value")""#,
        r#"Trace "$(Write-Item "value`")""#,
    ] {
        let analysis = run_clean(source);
        assert_eq!(
            str_len(&call(&analysis, "Write-Item").args[0]),
            Some(5),
            "{source}"
        );
    }
}

#[test]
fn attached_variable_segments_form_one_word_and_stop_at_whitespace() {
    for (source, longest) in [
        ("x $a/${b}:$c", "/"),
        ("x a/$b/${c}.d", "a/"),
        (r"Invoke-X $base\dir-${ver}-win64", "-win64"),
    ] {
        let analysis = run_clean(source);
        let (callee, _) = source.split_once(' ').expect("command and argument");
        let args = &call(&analysis, callee).args;
        assert_eq!(args.len(), 1, "{source}");
        assert_eq!(
            args[0].shape,
            ArgShape::Concat {
                longest_static: len(longest),
            },
            "{source}"
        );
    }

    let copy = run_clean("Copy-File $identifier-sbom.spdx.json $stage");
    let args = &call(&copy, "Copy-File").args;
    assert_eq!(args.len(), 2);
    assert_eq!(
        args[0].shape,
        ArgShape::Concat {
            longest_static: len("-sbom.spdx.json"),
        }
    );
    assert_eq!(args[1].shape, ArgShape::Ident("stage"));

    let send = run_clean("Send-Name $ -Continue");
    let args = &call(&send, "Send-Name").args;
    assert_eq!(args.len(), 2);
    assert_eq!(str_len(&args[0]), Some(len("$")));

    for source in ["x $a/${b", "x a/$b/${c", r"Invoke-X $base\dir-${ver"] {
        assert_rejected(source);
    }
}

#[test]
fn indexing_and_member_lists_do_not_split_command_or_method_arguments() {
    let indexed = run_clean(r#"Invoke-Thing -Match $s.Split("-")[0]"#);
    assert_eq!(call(&indexed, "Invoke-Thing").args.len(), 2);
    let split = call(&indexed, "$s.Split");
    assert_eq!(split.args.len(), 1);
    assert_eq!(str_len(&split.args[0]), Some(len("-")));

    let list = run_clean("Foo -Bar $x.M().Name, $y");
    assert_eq!(call(&list, "Foo").args.len(), 2);
    assert!(call(&list, "$x.M").args.is_empty());

    for source in [
        r#"Invoke-Thing -Match $s.Split("-")[0"#,
        "Foo -Bar $x.M().Name,",
    ] {
        assert_rejected(source);
    }
}

#[test]
fn generic_method_type_arguments_are_not_call_arguments() {
    let analysis = run_clean("[System.Linq.Enumerable]::Empty[int]()");
    let [empty] = analysis.facts.calls.as_slice() else {
        panic!(
            "expected one generic method call: {:?}",
            analysis.facts.calls
        );
    };
    assert!(empty.args.is_empty());
    assert_rejected("[System.Linq.Enumerable]::Empty[int](");
}

#[test]
fn a_variable_glob_is_one_expandable_argument_only_when_attached() {
    let analysis = run_clean("Get-LocalUser $basename*\n");
    let args = &call(&analysis, "Get-LocalUser").args;
    assert_eq!(args.len(), 1);
    assert_eq!(args[0].shape, ArgShape::Concat { longest_static: 1 });

    let separated = run_clean(
        "Get-LocalUser ${basename}*.txt\t$basename|Select-Object Name; Write-Output $basename *\n",
    );
    let args = &call(&separated, "Get-LocalUser").args;
    assert_eq!(args.len(), 2);
    assert_eq!(args[0].shape, ArgShape::Concat { longest_static: 5 });
    assert_eq!(args[1].shape, ArgShape::Ident("basename"));
    assert_eq!(call(&separated, "Select-Object").args.len(), 1);
    let args = &call(&separated, "Write-Output").args;
    assert_eq!(args.len(), 2);
    assert_eq!(args[0].shape, ArgShape::Ident("basename"));
    assert_eq!(str_len(&args[1]), Some(1));
}

#[test]
fn coalescing_keeps_the_fallback_call_and_method_argument_boundaries() {
    let analysis = run_clean("$cultureUsed = $culture ?? (Get-Culture)\n");
    let fallback = call(&analysis, "Get-Culture");
    assert!(fallback.args.is_empty());
    assert!(!fallback.initializes_binding);

    let conditional = run_clean("if ($a ?? $b) { [Math]::Max($x ?? $y ?? 0, $limit) }\n");
    let args = &call(&conditional, "[Math]::Max").args;
    assert_eq!(args.len(), 2);
    assert_eq!(args[1].shape, ArgShape::Ident("limit"));
}

#[test]
fn a_parenthesized_unary_comma_is_a_separate_argument_even_without_a_gap() {
    for source in [
        "$sanitizedReleaseContent = New-Object System.Collections.ArrayList(,$releaseContent)",
        "$sanitizedReleaseContent = New-Object System.Collections.ArrayList (,$releaseContent)",
    ] {
        let analysis = run_clean(source);
        let args = &call(&analysis, "New-Object").args;
        assert_eq!(args.len(), 2, "{source}");
        assert_eq!(
            str_len(&args[0]),
            Some(len("System.Collections.ArrayList")),
            "{source}"
        );
    }

    for source in [
        "Use-Value prefix(,$entries) $tail",
        "Use-Value prefix (,$entries) $tail",
    ] {
        let analysis = run_clean(source);
        let args = &call(&analysis, "Use-Value").args;
        assert_eq!(args.len(), 3, "{source}");
        assert_eq!(str_len(&args[0]), Some(len("prefix")), "{source}");
        assert_eq!(args[2].shape, ArgShape::Ident("tail"), "{source}");
    }
}

#[test]
fn a_unary_comma_in_a_method_argument_requires_its_own_parentheses() {
    for (callee, invalid, valid) in [
        ("[C]::M", "[C]::M(,$entries)", "[C]::M((,$entries))"),
        ("$obj.M", "$obj.M(,$entries)", "$obj.M((,$entries))"),
    ] {
        assert_rejected(invalid);
        let analysis = run_clean(valid);
        assert_eq!(call(&analysis, callee).args.len(), 1, "{valid}");
    }
}

#[test]
fn parentheses_allow_unary_comma_inside_a_coalescing_method_argument() {
    let analysis = run_clean("[Math]::Max($x ?? (,$item), $limit)\n");
    let args = &call(&analysis, "[Math]::Max").args;
    assert_eq!(args.len(), 2);
    assert_eq!(args[1].shape, ArgShape::Ident("limit"));
}

#[test]
fn a_ternary_method_argument_ends_after_its_coalescing_fallback() {
    let source = "[Math]::Max($ready ? $x : $y ?? 0, $limit)\n";
    let tree = assert_raw_clean(source);
    assert_eq!(
        operation(&tree, source, "$y ?? 0").kind(),
        "null_coalescing_argument_expression"
    );
    let analysis = run(source);
    let args = &call(&analysis, "[Math]::Max").args;
    assert_eq!(args.len(), 2);
    assert_eq!(args[1].shape, ArgShape::Ident("limit"));
}

#[test]
fn nested_prefix_operators_cannot_consume_a_method_argument_separator() {
    run_clean("[Math]::Max($x ?? -not !(,$item), $limit)\n");
    assert_rejected("[Math]::Max($x ?? -not !, $item, $limit)\n");
}

#[test]
fn dynamic_member_names_cannot_consume_a_method_argument_separator() {
    assert_rejected("[C]::M($a.,$b, $c)");
    assert_rejected("[C]::M($a.-not ,$b, $c)");

    run_clean("$a.,$b");
    run_clean("$a.-not ,$b");
    for source in [
        "[C]::M($a.$b, $c)",
        "[C]::M($a.-not $b, $c)",
        "[C]::M($a.(,$b), $c)",
        "[C]::M($a.$b[0,1], $c)",
    ] {
        let analysis = run_clean(source);
        let args = &call(&analysis, "[C]::M").args;
        assert_eq!(args.len(), 2, "{source}");
        assert_eq!(args[1].shape, ArgShape::Ident("c"), "{source}");
    }
}

fn operation<'tree>(
    tree: &'tree tree_sitter::Tree,
    source: &str,
    text: &str,
) -> tree_sitter::Node<'tree> {
    let start = source.find(text).expect("expression in source");
    let innermost = tree
        .root_node()
        .named_descendant_for_byte_range(start, start + text.len());
    let node = std::iter::successors(innermost, |node| node.parent())
        .find(|node| node.child_count() > 1)
        .expect("operator with operands");
    assert_eq!(&source[node.byte_range()], text, "{source}");
    node
}

#[test]
fn coalescing_is_left_associative_between_addition_and_comparison() {
    let expression = "$a + $b ?? $c ?? $d + $e -eq $f ?? $g -and $h ?? $i";
    let method = format!("[C]::M({expression}, $other)");
    for (source, logical, comparison, coalescing, additive) in [
        (
            expression,
            "logical_expression",
            "comparison_expression",
            "null_coalescing_expression",
            "additive_expression",
        ),
        (
            method.as_str(),
            "logical_argument_expression",
            "comparison_argument_expression",
            "null_coalescing_argument_expression",
            "additive_argument_expression",
        ),
    ] {
        let tree = assert_raw_clean(source);
        for (text, kind) in [
            (expression, logical),
            ("$a + $b ?? $c ?? $d + $e -eq $f ?? $g", comparison),
            ("$a + $b ?? $c ?? $d + $e", coalescing),
            ("$a + $b ?? $c", coalescing),
            ("$a + $b", additive),
            ("$d + $e", additive),
            ("$f ?? $g", coalescing),
            ("$h ?? $i", coalescing),
        ] {
            assert_eq!(operation(&tree, source, text).kind(), kind, "{text}");
        }
    }
}

#[test]
fn coalescing_binds_inside_ternary_conditions_and_both_branches() {
    let source = "$a ?? $b ? $c ?? $d : $e ? $n*2 : $f ?? 0";
    let tree = assert_raw_clean(source);
    for (text, kind) in [
        (source, "ternary_expression"),
        ("$a ?? $b", "null_coalescing_expression"),
        ("$c ?? $d", "null_coalescing_expression"),
        ("$e ? $n*2 : $f ?? 0", "ternary_expression"),
        ("$n*2", "multiplicative_expression"),
        ("$f ?? 0", "null_coalescing_expression"),
    ] {
        assert_eq!(operation(&tree, source, text).kind(), kind, "{text}");
    }
}

#[test]
fn coalescing_assignment_keeps_the_entire_fallback_as_its_value() {
    let source = "$cached ??= $candidate ?? $default";
    let tree = assert_raw_clean(source);
    let assignment = operation(&tree, source, source);
    assert_eq!(assignment.kind(), "assignment_expression");
    let operator = assignment.named_child(1).expect("assignment operator");
    assert_eq!(operator.kind(), "assignement_operator");
    assert_eq!(&source[operator.byte_range()], "??=");
    let value = assignment
        .child_by_field_name("value")
        .expect("assignment value");
    assert_eq!(&source[value.byte_range()], "$candidate ?? $default");
    assert_eq!(
        operation(&tree, source, "$candidate ?? $default").kind(),
        "null_coalescing_expression"
    );
}

#[test]
fn expression_operators_still_require_their_operands() {
    for source in [
        "$product = $basename*\n",
        "Write-Output ($basename*)\n",
        "$used = $culture ??\n",
        "$used ??=\n",
        "[Math]::Max($x ??, $limit)\n",
        "[Math]::Max($limit, $x ??)\n",
        "if ($culture ?? ) { 1 }\n",
        "$used = $culture ? ? $fallback\n",
        "$used = $culture ?? $fallback ? 1 :\n",
        "Get-LocalUser $basename*,\n",
    ] {
        assert_rejected(source);
    }
}

#[test]
fn native_options_with_an_attached_value_are_single_words() {
    let analysis = run_clean(OSV_PROTOS);
    let protoc = call(&analysis, "protoc");
    assert_eq!(
        protoc.args.iter().filter_map(str_len).collect::<Vec<_>>(),
        vec![
            len("-I=binary"),
            len("--go_out=binary/proto"),
            len("binary/proto/*.proto")
        ],
        "each option and the glob is its own word: {:?}",
        protoc.args
    );
    let go = run_clean(ECP_BUILD);
    let build = call(&go, "go");
    assert!(
        build
            .args
            .iter()
            .any(|a| str_len(a) == Some(len("-buildmode=c-shared"))),
        "-buildmode=c-shared is one word: {:?}",
        build.args
    );
    let bun = run_clean(BUN_ARGS);
    assert!(
        call(&bun, "cmake")
            .args
            .iter()
            .any(|a| str_len(a) == Some(len("--format=zip"))),
        "--format=zip is one word after a named call operator command"
    );
}

#[test]
fn a_variable_command_takes_a_long_option_with_a_variable_value() {
    let analysis = run_clean(ROCKSDB_RUNNER);
    let invoke = call(&analysis, "$exe");
    let expected = len("--gtest_filter=");
    assert!(
        invoke.args.iter().any(|a| matches!(
            a.shape,
            ArgShape::Concat { longest_static: l } if l == expected
        )),
        "the long option is one word with its variable discounted: {:?}",
        invoke.args
    );
}

#[test]
fn bare_word_lists_are_one_array_argument() {
    let analysis = run_clean(OAK_BASIC);
    let select = call(&analysis, "Select-Object");
    assert_eq!(
        select.args.len(),
        1,
        "one array argument: {:?}",
        select.args
    );
    assert_eq!(
        select.args[0].shape,
        ArgShape::Other,
        "an array is not a string"
    );
    let tight = run_clean("Select-Object Name,Length\n");
    assert_eq!(
        call(&tight, "Select-Object").args.len(),
        1,
        "no-space list is one argument"
    );
    let mixed = run_clean("foo a,\"b\",$c\n");
    assert_eq!(
        call(&mixed, "foo").args.len(),
        1,
        "mixed list is one argument"
    );
    let remove = run_clean(OSV_PROTOS);
    assert_eq!(
        call(&remove, "Remove-Item").args.len(),
        3,
        "the existing -Recurse -Force list control still yields three arguments"
    );
}

#[test]
fn gaps_before_the_comma_keep_the_list_one_argument() {
    for (source, shape) in [
        ("Select-Object Name ,Length\n", ArgShape::Other),
        ("Select-Object Name , Length , Id\n", ArgShape::Other),
        (
            "Select-Object Name <# by default #> , Length\n",
            ArgShape::Other,
        ),
        (
            "Select-Object Name , <# ascending #> Length\n",
            ArgShape::Other,
        ),
        (
            "Select-Object Name <# a #> , Length , <# b #> Id\n",
            ArgShape::Other,
        ),
        ("Write-Host Name , Length\n", ArgShape::Other),
        ("Copy-Item a.txt , b.txt\n", ArgShape::Other),
        ("foo a , \"b\"\n", ArgShape::Other),
        ("foo (1) , 2\n", ArgShape::Collection),
        ("foo $a , $b.c\n", ArgShape::Collection),
        ("Write-Output $a , $b\n", ArgShape::Collection),
    ] {
        let analysis = run_clean(source);
        let callee = source.split(' ').next().expect("a command name");
        let command = call(&analysis, callee);
        assert_eq!(
            command.args.len(),
            1,
            "expected one list argument: {source:?}"
        );
        assert_eq!(
            command.args[0].shape, shape,
            "expected an array: {source:?}"
        );
    }
}

#[test]
fn a_gap_does_not_excuse_a_missing_list_element_or_a_newline() {
    for source in [
        "Select-Object Name , , Length\n",
        "Select-Object Name ,\n",
        "Select-Object , Name\n",
        "Select-Object Name ,\n, Length\n",
        "Select-Object Name # line comment\n, Length\n",
        "Select-Object Name <# unclosed , Length\n",
    ] {
        let analysis = run(source);
        assert!(
            !analysis.timed_out && analysis.parse_error.is_some(),
            "must recover with a syntax error: {source:?}"
        );
    }
}

#[test]
fn an_option_value_may_be_a_comma_list() {
    let analysis = run_clean(NVIDIA_SMI);
    let smi = call(&analysis, "nvidia-smi");
    let words: Vec<u32> = smi.args.iter().filter_map(str_len).collect();
    let query = "--query-gpu=utilization.gpu,utilization.memory,memory.used";
    let format = "--format=csv,noheader,nounits";
    assert!(
        words.starts_with(&[len(query), len(format)]),
        "a native command gets each option, commas included, as one string (about_Parsing): {:?}",
        smi.args
    );
}

#[test]
fn attached_redirects_are_not_string_arguments() {
    for stream in ["", "1", "2", "3", "4", "5", "6", "*"] {
        for op in [">", ">>"] {
            for target in ["$null", "output.log", "\"file name\""] {
                let source = format!("cmd keep {stream}{op}{target}\n");
                let analysis = run_clean(&source);
                let args = &call(&analysis, "cmd").args;
                let words: Vec<_> =
                    args.iter()
                        .filter_map(|arg| match arg.shape {
                            ArgShape::Str { longest_static }
                            | ArgShape::Concat { longest_static } => Some(longest_static),
                            _ => None,
                        })
                        .collect();
                assert_eq!(words, [len("keep")], "{source:?}: {args:?}");
            }
        }
    }
}

#[test]
fn a_switch_clause_may_be_a_quoted_regex_that_ends_in_a_group() {
    let analysis = run_clean(REGEX_SWITCH);
    assert_eq!(
        analysis.facts.wildcard_arms.len(),
        1,
        "the default arm is still the one wildcard arm: {:?}",
        analysis.facts.wildcard_arms
    );
    run_clean("switch ($x) { \"a b\" { 1 } }\n");
    run_clean("switch ($x) { \"ab\" { 1 } 'cd' { 2 } abc { 3 } default { 4 } }\n");
    run_clean(
        "switch ($x) {\n    \"ab\" { 1 }\n    'cd' { 2 }\n    abc { 3 }\n    default { 4 }\n}\n",
    );
    let one_line = run_clean("switch -regex ($x) { \"^(a)$\" { 1 } default { 2 } }\n");
    assert_eq!(
        one_line.facts.wildcard_arms.len(),
        1,
        "clauses that share a line keep the default arm: {:?}",
        one_line.facts.wildcard_arms
    );
}

#[test]
fn multiplier_suffixes_and_numeric_prefixes_ignore_case() {
    let analysis = run_clean(NODE_PGO);
    let round = call(&analysis, "[math]::Round");
    assert_eq!(
        round.args.len(),
        2,
        "both arguments of Round are kept: {:?}",
        round.args
    );
    run_clean("$mask = 0XFF\n$big = 1E3\n$limit = 10GB\n$small = 3Kb\n");
    let arg = run_clean("foo 5MB\n");
    assert_eq!(
        call(&arg, "foo").args.len(),
        1,
        "5MB is one number argument"
    );
}

#[test]
fn a_constructor_may_chain_to_the_base_class() {
    let analysis = run_clean(OAK_BASIC);
    let names: Vec<&str> = analysis.facts.functions.iter().map(|f| f.name).collect();
    assert!(
        names.contains(&"Dog"),
        "the constructor is a function: {names:?}"
    );
    assert!(
        names.contains(&"Speak"),
        "the method after it is a function: {names:?}"
    );
    run_clean("class Dog : Animal {\n    Dog() : this(\"rex\") {}\n}\n");
}

#[test]
fn class_method_types_survive_either_modifier_order() {
    let analysis = run_clean("class C { [void] static First() {} static [void] Last() {} }");
    let methods: Vec<_> = analysis
        .facts
        .functions
        .iter()
        .map(|f| (f.name, f.missing_annotations.is_empty()))
        .collect();
    assert_eq!(methods, [("First", true), ("Last", true)]);
    let broken = run("class C { [int] [ValidateNotNull()] $x [string] $y }");
    assert!(!broken.timed_out && broken.parse_error.is_some());
}

fn sole_method(source: &str) -> (&str, Visibility, Option<&str>) {
    let analysis = run_clean(source);
    match analysis.facts.functions.as_slice() {
        [method] => (method.name, method.visibility, method.return_type),
        other => panic!("one method expected in {source}, got {other:?}"),
    }
}

fn assert_rejected(source: &str) {
    let analysis = run(source);
    assert!(
        !analysis.timed_out && analysis.parse_error.is_some(),
        "pwsh rejects {source}"
    );
}

#[test]
fn a_method_name_may_start_with_a_modifier_keyword() {
    // Names, IsHidden and ReturnType from the pwsh 7.7.1 FunctionMemberAst.
    for (source, want) in [
        (
            "class C { hidden [int] StaticCount() { return 1 } }",
            ("StaticCount", Visibility::Private, Some("[int]")),
        ),
        (
            "class C { static [string] hiddenText() { return '' } }",
            ("hiddenText", Visibility::Exported, Some("[string]")),
        ),
        (
            "class C { [int] StaticCount() { return 1 } }",
            ("StaticCount", Visibility::Exported, Some("[int]")),
        ),
        (
            "class C { [void] hiDDen2() {} }",
            ("hiDDen2", Visibility::Exported, Some("[void]")),
        ),
        (
            "class C { hiddenhidden() {} }",
            ("hiddenhidden", Visibility::Exported, None),
        ),
        (
            "class C { [void] static hidden staticCount() {} }",
            ("staticCount", Visibility::Private, Some("[void]")),
        ),
    ] {
        assert_eq!(sole_method(source), want, "{source}");
    }
    for source in [
        "class C { [void] Static() {} }",
        "class C { Hidden() {} }",
        "class C { static static [int] $x }",
        "class C { [int] static [string] $x }",
        "class C { [A] static [int] $x }",
    ] {
        assert_rejected(source);
    }
}

#[test]
fn a_hidden_modifier_hides_a_method_in_any_letter_case() {
    for (source, want) in [
        (
            "class C { Hidden [string] M() { return '' } }",
            Visibility::Private,
        ),
        (
            "class C { HIDDEN static [void] M() {} }",
            Visibility::Private,
        ),
        (
            "class C { [void] hiDDen static M() {} }",
            Visibility::Private,
        ),
        ("class C { STATIC [void] M() {} }", Visibility::Exported),
        (
            "class C { [string] M() { return '' } }",
            Visibility::Exported,
        ),
    ] {
        assert_eq!(sole_method(source).1, want, "{source}");
    }
}

#[test]
fn a_constructor_matches_its_class_name_in_any_letter_case() {
    // pwsh 7.7.1 sets IsConstructor on widget and WIDGET, not on Widgetry.
    let analysis = run_clean("class Widget { widget() {} Widgetry() {} WIDGET([int]$n) {} }");
    let missing: Vec<_> = analysis
        .facts
        .functions
        .iter()
        .map(|f| (f.name, f.missing_annotations.clone()))
        .collect();
    assert_eq!(
        missing,
        [
            ("widget", vec![]),
            ("Widgetry", vec!["return"]),
            ("WIDGET", vec![])
        ]
    );
}

#[test]
fn unicode_class_names_keep_constructor_and_modifier_boundaries() {
    for (source, name) in [
        ("class Äpfel { äpfel() {} }", "äpfel"),
        ("class Ω { ω() {} }", "ω"),
    ] {
        let analysis = run_clean(source);
        let method = &analysis.facts.functions[0];
        assert_eq!(method.name, name);
        assert!(method.missing_annotations.is_empty(), "{source}");
    }
    for name in ["HiddenÉté", "Staticδ", "变量", "Hidden١", "Ābc", "Hidden中"] {
        let source = format!("class C {{ [void] {name}() {{}} }}");
        assert_eq!(
            sole_method(&source),
            (name, Visibility::Exported, Some("[void]"))
        );
    }
    for source in [
        "class C { static Static() {} }",
        "class C { hidden [void] Hidden() {} }",
        "class C { [void] Hidden𐐷() {} }",
    ] {
        assert_rejected(source);
    }
}

#[test]
fn constructor_defaults_and_enum_initializers_require_complete_values() {
    assert_eq!(
        sole_method(r#"class C { C([string]$x = "") {} }"#),
        ("C", Visibility::Exported, None)
    );
    let enumeration = run_clean("enum E { Item = [int]::MaxValue }");
    assert!(enumeration.facts.calls.is_empty());

    for source in [
        "class C { C([string]$x = ) {} }",
        "enum E { Item = [int]:: }",
    ] {
        assert_rejected(source);
    }
}

#[test]
fn a_parameter_default_may_be_a_type_literal() {
    run_clean(
        "param(\n    [Type]\n    $ExceptionType = [Exception],\n\n    [Parameter(ParameterSetName = 'Default')]\n    [string]\n    $ExceptionMessage\n)\n",
    );
    run_clean("param(\n    $T = [Exception],\n    [string] $M\n)\n");
    run_clean("param($a = 1, $b)\n");
}

#[test]
fn an_attribute_list_may_precede_a_function_statement() {
    run_clean("[Alias('x')] function f { }\n");
    run_clean("[OutputType([int])]\nfunction g { $true }\n");
}

#[test]
fn a_variable_word_may_trail_non_member_dots() {
    // Argument mode: `$EndDate...` and `$v..$w` are one expandable word;
    // `$v.foo` stays member access (powershell-scripts report files).
    run_clean(
        "Write-Host `nRetrieving events from $StartDate to $EndDate...\n\
        Write-Host $v..$w\n\
        $y = $v.foo\n",
    );

    // Same competition inside command arguments: a `.` followed by an
    // identifier char must still open a member name, not a word.
    let language: tree_sitter::Language = tree_sitter_powershell::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language)
        .expect("powershell language loads");
    let tree = parser
        .parse("Write-Output $v.foo\n", None)
        .expect("parser returns a tree");
    let sexp = tree.root_node().to_sexp();
    assert!(
        !tree.root_node().has_error() && sexp.contains("member_access"),
        "argument $v.foo must stay member access, sexp: {sexp}"
    );
    assert!(
        !sexp.contains("generic_token"),
        "argument $v.foo must not flatten into a word, sexp: {sexp}"
    );
    let trailing_dot = run_clean("Write-Output $(Get-Item).\n");
    let args = &call(&trailing_dot, "Write-Output").args;
    assert_eq!(args.len(), 2);
    assert_eq!(str_len(&args[1]), Some(1));
    assert_rejected("Write-Output $(Get-Item)./x\n");
}

#[test]
fn escaped_quotes_delimit_strings_in_interpolated_subexpressions() {
    let source = r##"$name = "x/$((Get-Date).ToString(`"yyMMddHHmmss`", `"# $tag`")) # `"text`"""##;
    let tree = assert_raw_clean(source);
    let root = tree.root_node();
    for (text, kind) in [
        ("Get-Date", "command_name"),
        (
            r##"(Get-Date).ToString(`"yyMMddHHmmss`", `"# $tag`")"##,
            "invokation_expression",
        ),
        (r#"`"yyMMddHHmmss`""#, "expandable_string_literal"),
        ("$tag", "variable"),
    ] {
        let start = source.find(text).expect("fragment in source");
        let node = root
            .named_descendant_for_byte_range(start, start + text.len())
            .expect("fragment in syntax tree");
        assert_eq!(node.kind(), kind, "{text}");
        assert_eq!(&source[node.byte_range()], text);
    }
    assert!(!root.to_sexp().contains("(comment"));

    for valid in [
        r#""$($date.ToString(`"a"))""#,
        r#"$name = "x/$((Get-Date).ToString(`"yyMMddHHmmss`"))""#,
        "\"$($date.ToString(\r\n `\"a\r\nb`\",\r\n `\"c`\"))\"",
        r#""$($date.ToString(`"abc$($x.Test())`"))""#,
        r#"$v=`"abc`""#,
    ] {
        run_clean(valid);
    }
    for invalid in [
        r#""$($date.ToString(`"abc))""#,
        r#"$date.ToString(`"A`")"#,
        r#"$v=$($date.ToString(`"x`"))"#,
        r#""$(Get-Date)"; $date.ToString(`"A`")"#,
    ] {
        assert_rejected(invalid);
    }
}

#[test]
fn a_leading_quoted_argument_ends_before_the_next_escape() {
    let progress = run_clean(
        "Write-Progress -Activity \"`n text $CurrentEnd..\"`n\" count: $ProcessedAuditCount\"\n",
    );
    assert_eq!(call(&progress, "Write-Progress").args.len(), 3);
    let output = run_clean("Write-Output \"a\"`n\"b\"\n");
    assert_eq!(call(&output, "Write-Output").args.len(), 2);
}

#[test]
fn adjacent_subexpression_segments_are_separate_command_arguments() {
    let prefixed = run_clean("Write-Output $(Get-Location)/dir/file.txt -Next value\n");
    let args = &call(&prefixed, "Write-Output").args;
    assert_eq!(
        args.len(),
        4,
        "adjacent segments are separate arguments: {args:?}"
    );
    assert_eq!(args[0].shape, ArgShape::Other);
    assert_eq!(str_len(&args[1]), Some(len("/dir/file.txt")));
    assert_eq!(args[2].shape, ArgShape::Other);
    assert_eq!(args[3].shape, ArgShape::Other);
    assert!(call(&prefixed, "Get-Location").args.is_empty());

    let quoted = run_clean("Write-Output \"A \"B.$($n)\" C\" end\n");
    let args = &call(&quoted, "Write-Output").args;
    assert_eq!(
        args.len(),
        3,
        "adjacent segments are separate arguments: {args:?}"
    );
    assert_eq!(str_len(&args[0]), Some(len("A ")));
    assert_eq!(
        args[1].shape,
        ArgShape::Concat {
            longest_static: len("B."),
        }
    );
    assert_eq!(str_len(&args[2]), Some(len("end")));

    let joined = run_clean("Write-Output \"a\"$($n)\"b\" -Verbose\n");
    let args = &call(&joined, "Write-Output").args;
    assert_eq!(
        args.len(),
        4,
        "adjacent segments are separate arguments: {args:?}"
    );
    assert_eq!(str_len(&args[0]), Some(1));
    assert_eq!(args[1].shape, ArgShape::Other);
    assert_eq!(str_len(&args[2]), Some(1));
    assert_eq!(args[3].shape, ArgShape::Other);

    let nested = run_clean("Write-Output $(Get-Thing $(Get-Location)/inner.txt)/outer tail\n");
    let args = &call(&nested, "Write-Output").args;
    assert_eq!(
        args.len(),
        3,
        "adjacent segments are separate arguments: {args:?}"
    );
    assert_eq!(args[0].shape, ArgShape::Other);
    assert_eq!(str_len(&args[1]), Some(len("/outer")));
    assert_eq!(str_len(&args[2]), Some(len("tail")));
    let thing = &call(&nested, "Get-Thing").args;
    assert_eq!(
        thing.len(),
        2,
        "the inner segments are separate arguments: {thing:?}"
    );
    assert_eq!(thing[0].shape, ArgShape::Other);
    assert_eq!(str_len(&thing[1]), Some(len("/inner.txt")));
    assert!(call(&nested, "Get-Location").args.is_empty());

    let separated = run_clean("Write-Output $(Get-Location) $(Get-Date)\n");
    assert_eq!(call(&separated, "Write-Output").args.len(), 2);
    assert!(call(&separated, "Get-Location").args.is_empty());
    assert!(call(&separated, "Get-Date").args.is_empty());

    for source in [
        "Write-Output $s.foo$(Get-Value)",
        "Write-Output $(Get-Value)$s.foo",
        "Write-Output \"lit\"$s.foo",
    ] {
        let analysis = run_clean(source);
        assert_eq!(call(&analysis, "Write-Output").args.len(), 2, "{source:?}");
    }

    let expression = run_clean("Write-Output (\"a\" + $($n) + \"b\")\n");
    let args = &call(&expression, "Write-Output").args;
    assert_eq!(
        args.len(),
        1,
        "the parenthesized expression is one argument: {args:?}"
    );
    assert_eq!(args[0].shape, ArgShape::Concat { longest_static: 1 });

    let member = run_clean("$s.Replace(\"a$($n)b\", \"c\")\n");
    let args = &call(&member, "$s.Replace").args;
    assert_eq!(
        args.len(),
        2,
        "the member call keeps both arguments: {args:?}"
    );
    assert_eq!(args[0].shape, ArgShape::Concat { longest_static: 1 });
    assert_eq!(str_len(&args[1]), Some(len("c")));

    for source in [
        "Write-Output $(Get-Location/dir/file.txt -Next value\n",
        "Write-Output \"A \"B.$($n\" C\" end\n",
        "Write-Output \"a\"$($n\"b\" -Verbose\n",
        "Write-Output $(Get-Thing $(Get-Location)/inner.txt/outer tail\n",
    ] {
        assert_rejected(source);
    }
}

#[test]
fn a_script_block_can_directly_follow_a_quoted_command_argument() {
    for source in [
        "It \"case {name}\"{ Write-Output $ok }\n",
        "It 'case {name}'{ Write-Output $ok }\n",
    ] {
        let analysis = run_clean(source);
        let outer = call(&analysis, "It");
        assert_eq!(outer.args.len(), 2, "{source}");
        assert_eq!(str_len(&outer.args[0]), Some(len("case {name}")));
        assert_eq!(call(&analysis, "Write-Output").args.len(), 1);
    }
    for (source, shape) in [
        (
            "It \"case {0}\"{ Write-Output $ok }\n",
            ArgShape::Str {
                longest_static: len("case {0}"),
            },
        ),
        (
            "It \"case ${name}\"{ Write-Output $ok }\n",
            ArgShape::Concat {
                longest_static: len("case "),
            },
        ),
        (
            "It \"{prefix} $name\"{ Write-Output $ok }\n",
            ArgShape::Concat {
                longest_static: len("{prefix} "),
            },
        ),
        (
            "It \"case `u{000041}x\"{ Write-Output $ok }\n",
            ArgShape::Str {
                longest_static: len("case "),
            },
        ),
    ] {
        let analysis = run_clean(source);
        let args = &call(&analysis, "It").args;
        assert_eq!(args.len(), 2, "{source}");
        assert_eq!(args[0].shape, shape, "{source}");
        assert_eq!(call(&analysis, "Write-Output").args.len(), 1);
    }
    let formatted = run_clean("Write-Host (\"case {0}\" -f $name)\n");
    assert_eq!(
        call(&formatted, "Write-Host").args[0].shape,
        ArgShape::Concat {
            longest_static: len("case ")
        },
    );
    let escaped = run_clean("It \"name\"`{literal`}\n");
    assert_eq!(call(&escaped, "It").args.len(), 2);
    assert_eq!(str_len(&call(&escaped, "It").args[0]), Some(len("name")));
    let truncated = "It \"name\"{ Write-Output $x\n";
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_powershell::LANGUAGE.into())
        .expect("powershell language loads");
    let tree = parser
        .parse(truncated, None)
        .expect("parser returns a tree");
    assert!(tree.root_node().has_error(), "{truncated:?}");
    let analysis = run(truncated);
    assert!(!analysis.timed_out, "{truncated:?}");
    assert!(analysis.parse_error.is_some(), "{truncated:?}");
}

#[test]
fn a_here_string_terminator_must_start_at_column_zero() {
    for nl in ["\n", "\r\n"] {
        for (open, close, quote) in [("@\"", "\"@", '"'), ("@'", "'@", '\'')] {
            let bodies: Vec<Vec<String>> = vec![
                vec![],
                vec![String::new()],
                vec![String::new(), format!("{quote}quoted")],
                vec![quote.to_string()],
                vec!["first".into(), quote.to_string(), "$v".into()],
                vec![format!("  {quote}@")],
            ];
            for body in bodies {
                let mut lines = vec![format!("$x = {open}")];
                lines.extend(body);
                lines.push(close.to_string());
                lines.push("function handle($a) { $a }".to_string());
                let source = format!("{}{nl}", lines.join(nl));
                let analysis = run_clean(&source);
                assert!(
                    analysis
                        .facts
                        .functions
                        .iter()
                        .any(|function| function.name == "handle"),
                    "trailing function must survive the here-string in {source:?}"
                );
            }
            for header in ["\t", "\u{a0}"] {
                let source = format!("$x = {open}{header}{nl}abc{nl}{close}{nl}handle $x{nl}");
                let analysis = run_clean(&source);
                assert_eq!(call(&analysis, "handle").args.len(), 1, "{source:?}");
            }
        }
    }
}

#[test]
fn malformed_here_string_headers_and_missing_terminators_are_rejected() {
    for nl in ["\n", "\r\n"] {
        for (open, close) in [("@\"", "\"@"), ("@'", "'@")] {
            for source in [
                format!("$x = {open} suffix{nl}abc{nl}{close}{nl}"),
                format!("$x = {open}\u{200b}{nl}abc{nl}{close}{nl}"),
                format!("$x = {open}{nl}abc{nl}"),
            ] {
                assert_rejected(&source);
            }
        }
    }
}
