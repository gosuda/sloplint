//! Valid Ruby that the pinned tree-sitter-ruby 0.23.1 grammar rejected.
//!
//! Every repro here is valid input for `ruby -c`. The vendored grammar under
//! `vendor/tree-sitter-ruby` accepts it; the published crate reported a parse
//! error for each one. The control tests read facts from the parsed tree, so a
//! node-shape regression shows up as a changed fact and not only as a new error.
//!
//! Three gaps are fixed: a `=begin` block comment that ended too early, a
//! method named `self` or `super` (`def self`), which the grammar read as
//! the start of `def self.name`, and a quoted global variable such as `:$'`.
//!
//! Nested heredocs inside a multiline interpolation parse too. Ruby reads
//! pending heredoc bodies depth-first, so both inner bodies are scanned
//! before the outer body resumes.

use std::sync::LazyLock;

use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run(source: &str) -> Analysis<'_> {
    let input = FileInput {
        lang: Lang::Ruby,
        path: "gap.rb",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

/// first_error_pos cannot see hidden MISSING recovery nodes, so a clean
/// `parse_error` alone could false-green; the raw tree must be healthy too.
fn assert_raw_clean(source: &str) {
    let language: tree_sitter::Language = tree_sitter_ruby::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("ruby language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    assert!(
        !root.has_error() && !root.to_sexp().contains("MISSING"),
        "raw tree must be error-free, sexp: {}",
        root.to_sexp()
    );
}

fn run_clean(source: &str) -> Analysis<'_> {
    assert_raw_clean(source);
    let analysis = run(source);
    assert!(
        analysis.parse_error.is_none(),
        "valid Ruby must parse cleanly, first error at {:?} in:\n{source}",
        analysis.parse_error
    );
    analysis
}

fn function_names<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.functions.iter().map(|f| f.name).collect()
}

fn callees<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.calls.iter().map(|c| c.callee).collect()
}

#[test]
fn ruby_parameters_hide_wrapper_reads_only_inside_their_closure() {
    let mut config = sloplint_core::Config::default();
    config.project.strictness = sloplint_core::Strictness::Strict;
    let rules = sloplint_core::RuleSet::new(&config, &sloplint_core::RuleFilter::default())
        .expect("strict rules resolve");
    for (body, report) in [
        ("->(render) { display(render) }", true),
        ("->(value = render(1)) { display(value) }", true),
        ("->(render) { -> { display(render) } }", true),
        ("-> render do display(render) end", true),
        ("->((item, render)) { display(render) }", true),
        ("->(render: nil) { display(render) }", true),
        (
            "->(render) { items.each { |render| display(render) }; display(render) }",
            true,
        ),
        (
            "->(render) { display(render) }; -> { display(render) }",
            false,
        ),
        ("->(render) { render = current }; register(render)", false),
        ("->(render) { def nested; display(render); end }", false),
        ("->(value = render) { display(value) }", false),
        ("items.each { |item; render| display(render) }", true),
        (
            "items.each { |render| display(render) }; register(render)",
            false,
        ),
        (
            "items.each do |render| display(render) end; register(render)",
            false,
        ),
    ] {
        let source = format!("def render(s)\n  format(s)\nend\ndef show\n  {body}\nend\n");
        let analysis = run_clean(&source);
        let reported = rules.check_file(&analysis.facts).iter().any(|finding| {
            finding.rule.as_ref() == "slop/passthrough-wrapper" && finding.line == 1
        });
        assert_eq!(reported, report, "{source}");
    }
}

#[test]
fn lambda_parameter_reads_are_not_method_invocations() {
    use sloplint_core::facts::ArgShape;

    let analysis =
        run_clean("->(render) { display(render); display(render(1)); display(self.render(1)) }\n");
    assert!(analysis.facts.functions.is_empty());
    assert!(
        matches!(analysis.facts.closure_scopes.as_slice(), [scope] if scope.names == ["render"])
    );
    assert_eq!(
        callees(&analysis),
        ["display", "display", "render", "display", "self.render"]
    );
    let arguments: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .filter(|call| call.callee == "display")
        .map(|call| &call.args[0].shape)
        .collect();
    assert_eq!(
        arguments,
        [
            &ArgShape::Ident("render"),
            &ArgShape::Other,
            &ArgShape::Other
        ]
    );
}

#[test]
fn a_midline_end_word_does_not_close_the_block_comment() {
    let analysis = run_clean("=begin\nthis has =end with spaces after it\n=end\nputs 1\n");
    assert_eq!(callees(&analysis), ["puts"]);
}

#[test]
fn an_indented_end_word_does_not_close_the_block_comment() {
    let analysis = run_clean("=begin\n  =end\n=end\nputs 1\n");
    assert_eq!(callees(&analysis), ["puts"]);
}

#[test]
fn an_end_word_with_a_letter_suffix_does_not_close_the_block_comment() {
    let analysis = run_clean("=begin\n=endpoint\n=ends here\n=end\nputs 1\n");
    assert_eq!(callees(&analysis), ["puts"]);
}

#[test]
fn trailing_text_on_the_end_line_stays_inside_the_comment() {
    let analysis = run_clean("=begin some title\nbody\n=end trailing text\nputs 1\n");
    assert_eq!(callees(&analysis), ["puts"]);
}

#[test]
fn an_end_word_at_end_of_input_without_a_newline_closes_the_comment() {
    let analysis = run_clean("=begin\nx\n=end");
    assert!(
        analysis.facts.calls.is_empty(),
        "end word without newline records no calls: {:?}",
        analysis.facts.calls
    );
}

#[test]
fn a_block_comment_with_crlf_line_endings_parses() {
    let analysis = run_clean("=begin\r\nx\r\n=end\r\nputs 1\r\n");
    assert_eq!(callees(&analysis), ["puts"]);
}

#[test]
fn a_block_comment_between_methods_keeps_both_methods() {
    let source = "def a\n  1\nend\n=begin\ndoc with =end in the text\n=end\ndef b\n  2\nend\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["a", "b"]);
}

#[test]
fn a_hash_comment_before_a_method_still_counts_as_a_function() {
    let analysis = run_clean("# doc\ndef f\n  1\nend\n");
    assert_eq!(function_names(&analysis), ["f"]);
}

#[test]
fn a_heredoc_opened_in_a_single_line_interpolation_parses() {
    let source = "def build\n  n = [1, \"#{<<NN1}\", 3,\n  nn1\nNN1\n    4]\n  n\nend\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["build"]);
}

#[test]
fn a_quote_right_after_a_quoted_global_variable_does_not_open_a_string() {
    let source = "x = :$' + 1\ny = :$`\n";
    let analysis = run_clean(source);
    assert!(callees(&analysis).is_empty());
}

#[test]
fn a_quoted_global_variable_is_a_case_pattern_and_a_hash_value() {
    let analysis = run_clean("case :$'\nwhen :$' then h = { key: :$\", other: :$' }\nend\n");
    assert!(callees(&analysis).is_empty());
}

#[test]
fn every_punctuation_global_variable_symbol_parses() {
    run_clean(
        "p(:$&, :$`, :$+, :$1, :$!, :$@, :$:, :$<, :$>, :$,, :$;, :$., :$/, :$\\, :$_, :$0, :$?, :$~, :$$)\n",
    );
}

#[test]
fn a_dollar_without_a_name_is_still_an_error() {
    for source in ["x = :$\n", "x = :$ \n"] {
        let analysis = run(source);
        assert!(analysis.parse_error.is_some(), "{source:?} must not parse");
    }
}

#[test]
fn sibling_heredocs_on_one_line_still_parse_in_order() {
    let source = "def build\n  c = [<<CCC1, <<\"CCC2\", <<'CCC3']\n  c1\nCCC1\nc 2\nCCC2\nc  3\nCCC3\n  c\nend\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["build"]);
}

#[test]
fn only_a_whole_line_can_end_an_indented_heredoc() {
    let analysis = run_clean("def build\n  a = <<-END\n#{42}END\nbody\n  END\n  a\nend\n");
    assert_eq!(function_names(&analysis), ["build"]);
    for body in [r"EN\n", r"E\\ND", r"END\n", "EN#{1}", "ENDEND"] {
        let source = format!("def f\n  s = <<-END\n{body}\nEND\n  s\nend\n");
        assert_eq!(function_names(&run_clean(&source)), ["f"], "{source}");
    }
    for source in [
        "a = <<-END\n#{42}END\n",
        "a = <<-END\n  END \n",
        "a = <<END\nbody\n",
    ] {
        assert!(run(source).parse_error.is_some(), "{source}");
    }
}

#[test]
fn nested_heredocs_in_a_multiline_interpolation_scan_their_inner_bodies() {
    let source = concat!(
        "def build(flag)\n",
        "  text = <<-OUTER\n",
        "before #{\n",
        "  if flag; <<-INNER\n",
        "inner body\n",
        "INNER\n",
        "  else; <<-ALT\n",
        "alt body\n",
        "ALT\n",
        "end}\n",
        "outer tail\n",
        "OUTER\n",
        "  text\n",
        "end\n",
        "\n",
        "def after(flag)\n",
        "  build(flag)\n",
        "end\n",
        "\n",
        "after(true)\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["build", "after"]);
    assert_eq!(callees(&analysis), ["build", "after"]);

    let sibling_source = concat!(
        "def build\n",
        "  text = <<-OUTER\n",
        "#{[<<-LEFT, <<-RIGHT]}\n",
        "left body\n",
        "LEFT\n",
        "right body\n",
        "RIGHT\n",
        "OUTER\n",
        "  text\n",
        "end\n",
    );
    let sibling_analysis = run_clean(sibling_source);
    assert_eq!(function_names(&sibling_analysis), ["build"]);

    for (malformed, message) in [
        (
            source.replace("end}\n", "}\n"),
            "a missing inner `end` must not parse",
        ),
        (
            source.replace("inner body\nINNER\n", "inner body\n"),
            "a missing INNER terminator must not parse",
        ),
    ] {
        let analysis = run(&malformed);
        assert!(analysis.parse_error.is_some(), "{message}");
    }
}

#[test]
fn an_unterminated_block_comment_still_reports_a_parse_error() {
    let analysis = run("=begin\nfoo\nputs 1\n");
    assert!(
        analysis.parse_error.is_some(),
        "a missing `=end` must not parse"
    );
}

#[test]
fn an_end_word_with_a_letter_suffix_at_end_of_input_still_reports_a_parse_error() {
    let analysis = run("=begin\n=endx\n");
    assert!(
        analysis.parse_error.is_some(),
        "`=endx` must not close the comment"
    );
}

#[test]
fn a_method_named_self_parses_as_a_method() {
    let analysis = run_clean("class T\n  def self\n    1\n  end\nend\n");
    assert_eq!(function_names(&analysis), ["self"]);
    let types: Vec<_> = analysis.facts.types.iter().map(|t| t.name).collect();
    assert_eq!(types, ["T"]);
}

#[test]
fn a_method_named_self_with_parameters_or_on_one_line_parses() {
    let source = concat!(
        "def self(a)\n  a\nend\n",
        "def self a, b\n  a\nend\n",
        "def self() 1 end\n",
        "def self; 1; end\n",
        "def self; end\n",
        "x = def self; 1; end\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["self"; 6]);
}

#[test]
fn an_endless_method_named_self_parses() {
    let analysis = run_clean("def self = 1\ndef self(a) = a\n");
    assert_eq!(function_names(&analysis), ["self", "self"]);
}

#[test]
fn a_setter_named_self_parses_as_one_method() {
    let analysis = run_clean("def self=(v)\n  @v = v\nend\n");
    assert_eq!(
        function_names(&analysis),
        ["self="],
        "one method, not an endless `def self` followed by loose statements"
    );
}

#[test]
fn a_method_named_super_parses() {
    let analysis = run_clean("def super\n  1\nend\ndef super(a)\n  a\nend\n");
    assert_eq!(function_names(&analysis), ["super", "super"]);
}

#[test]
fn a_method_named_self_beside_a_singleton_method_on_self_keeps_both() {
    let source = "class T\n  def self\n    1\n  end\n\n  def self.build\n    new\n  end\nend\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["self", "build"]);
}

#[test]
fn singleton_methods_named_self_and_super_keep_their_names() {
    let source = "def self.self\n  1\nend\ndef self.super\n  1\nend\ndef self::self\n  1\nend\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["self", "super", "self"]);
}

#[test]
fn alias_and_undef_with_self_still_parse() {
    let analysis = run_clean("alias self foo\nalias foo self\nundef self, super\n");
    assert!(
        analysis.facts.functions.is_empty(),
        "alias/undef with self records no functions: {:?}",
        analysis.facts.functions
    );
}

#[test]
fn an_unterminated_method_named_self_still_reports_a_parse_error() {
    let analysis = run("def self\n  1\n");
    assert!(
        analysis.parse_error.is_some(),
        "a missing `end` after `def self` must not parse"
    );
}

#[test]
fn an_unterminated_singleton_method_on_self_still_reports_a_parse_error() {
    let analysis = run("def self.build\n  1\n");
    assert!(
        analysis.parse_error.is_some(),
        "a missing `end` after `def self.build` must not parse"
    );
}

#[test]
fn a_method_named_self_with_a_rescue_modifier_and_no_equals_still_reports_a_parse_error() {
    let analysis = run("def self rescue 1\n");
    assert!(
        analysis.parse_error.is_some(),
        "`def self rescue 1` is not valid Ruby: an endless method needs `=`"
    );
}

#[test]
fn a_missing_end_still_reports_a_parse_error() {
    let analysis = run("def f\n  1\n");
    let pos = analysis
        .parse_error
        .expect("a missing `end` must not parse");
    assert!(pos.line >= 1, "missing end reports a line: {pos:?}");
}

#[test]
fn command_blocks_keep_each_chained_argument_list_separate() {
    let source = "def outer(item)\n  process item do |entry|\n    inside(entry)\n  end.finish(1, 2).each { |x| call(x) }\nend\ndef following = 1\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["outer", "following"]);
    let mut calls: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .map(|call| (call.callee, call.args.len()))
        .collect();
    calls.sort_unstable();
    assert_eq!(
        calls,
        [
            ("call", 1),
            ("each", 0),
            ("finish", 2),
            ("inside", 1),
            ("process", 1)
        ]
    );
}

#[test]
fn implicit_call_keeps_its_receiver_and_arguments() {
    for source in ["target.(a, b)", "target. (a, b)", "target&.(a, b)"] {
        let analysis = run_clean(source);
        assert_eq!(callees(&analysis), ["call"]);
        let call = &analysis.facts.calls[0];
        assert_eq!(call.callee_root, Some("target"));
        assert_eq!(call.args.len(), 2);
    }
}

#[test]
fn endless_commands_end_at_the_next_definition() {
    let source =
        "def read = increment 42\ndef self.read = increment -1\ndef subtract = value - 1\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["read", "read", "subtract"]);
    assert_eq!(callees(&analysis), ["increment", "increment"]);
    assert!(analysis.facts.calls.iter().all(|call| call.args.len() == 1));
    run_clean(
        "def or(x) = x\ndef and(x) = x\ndef report = not available value\ndef retrying = fetch key rescue recover(1)\n",
    );
}

#[test]
fn incomplete_chains_and_invalid_endless_bodies_report_errors() {
    for source in [
        "process item do |entry|\n  inside(entry)\n",
        "process item do\n  work\nend.finish(1, 2\n",
        "process item do\n  work\nend.",
        "def f = run 2,",
        "def f = run arg do end.finish(1)",
        "def f = run arg and check",
        "def f = run arg or check",
        "def name=(v) = v",
        "def self.name=(v) = v",
        "def []=(i, v) = save i, v",
    ] {
        assert!(run(source).parse_error.is_some(), "{source}");
    }
}

#[test]
fn unicode_symbol_names_parse_without_swallowing_following_punctuation() {
    for source in [
        "value = :\u{10400}\n",
        "value = :\u{6F22}\u{5B57}\n",
        "value = :\u{222B}\n",
        "value = :\u{1D49C}\n",
        "value = :a\u{301}\n",
    ] {
        run_clean(source);
    }
    let source = concat!(
        "register(:\u{10400}, label: :\u{222B}, other: :a\u{301})\n",
        "after(:\u{1D49C})\n",
        "values = [:\u{6F22}\u{5B57}]\n",
    );
    let analysis = run_clean(source);
    assert_eq!(callees(&analysis), ["register", "after"]);
    assert_eq!(analysis.facts.calls[0].args.len(), 3);
    assert_eq!(analysis.facts.calls[1].args.len(), 1);
    let analysis = run("value = :\n");
    assert!(
        analysis.parse_error.is_some() && !analysis.timed_out,
        "a lone colon must report a parse error instead of timing out"
    );
    let mut batch = String::new();
    let mut calls = 0;
    for code in 0x4E00..=0x4EFF {
        let c = char::from_u32(code).expect("CJK range yields valid chars");
        batch.push_str(&format!("register(:{c}, :next)\n"));
        calls += 1;
    }
    for c in ['\u{4E2C}', '\u{4E3A}', '\u{4E29}', '\u{4E3D}'] {
        batch.push_str(&format!("register(:a{c}, :next)\n"));
        calls += 1;
    }
    let analysis = run_clean(&batch);
    assert_eq!(analysis.facts.calls.len(), calls);
    assert!(
        analysis
            .facts
            .calls
            .iter()
            .all(|call| call.callee == "register" && call.args.len() == 2),
        "every register call keeps :next as its second argument"
    );
}
