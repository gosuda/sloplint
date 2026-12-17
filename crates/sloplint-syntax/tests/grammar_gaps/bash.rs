//! Bash 0.25.1 grammar gaps and controls. Some valid inputs still need
//! recovery. Check the reported gap and the facts sloplint recovers.

use std::sync::LazyLock;

use sloplint_core::facts::ArgShape;
use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run(source: &str) -> Analysis<'_> {
    let input = FileInput {
        lang: Lang::Bash,
        path: "gap.sh",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

/// first_error_pos cannot see hidden MISSING recovery nodes, so a clean
/// `parse_error` alone could false-green; the raw tree must be healthy too.
fn assert_raw_clean(source: &str) {
    let language: tree_sitter::Language = tree_sitter_bash::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("bash language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    assert!(
        !root.has_error() && !root.to_sexp().contains("MISSING"),
        "raw tree must be error-free, sexp: {} in:\n{source}",
        root.to_sexp()
    );
}

fn run_clean(source: &str) -> Analysis<'_> {
    assert_raw_clean(source);
    let analysis = run(source);
    assert!(
        analysis.parse_error.is_none(),
        "valid Bash must parse cleanly, first error at {:?} in:\n{source}",
        analysis.parse_error
    );
    analysis
}

fn run_known_gap(source: &str) -> Analysis<'_> {
    let analysis = run(source);
    assert!(!analysis.timed_out);
    assert!(
        analysis.parse_error.is_some(),
        "expected a gap in:\n{source}"
    );
    analysis
}

fn callees<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.calls.iter().map(|c| c.callee).collect()
}

fn function_names<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.functions.iter().map(|f| f.name).collect()
}

#[test]
fn a_here_string_after_a_file_redirect_preserves_the_call() {
    let source = "f() {\n  tee -a $c >/dev/null <<<\"x $y\"\n}\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    let tee: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .filter(|c| c.callee == "tee")
        .collect();
    assert_eq!(tee.len(), 1, "one `tee` call: {:?}", analysis.facts.calls);
    assert_eq!(
        tee[0].args.len(),
        2,
        "`-a` and `$c` are the arguments; the redirects are not"
    );
}

#[test]
fn mixed_redirects_preserve_the_calls() {
    let analysis = run_clean("cat 2>&1 <<<x\ncat >f <<<x >g\ncat <<<x\n");
    assert_eq!(callees(&analysis), ["cat", "cat", "cat"]);
}

#[test]
fn a_here_string_after_a_quoted_path_keeps_the_next_command_separate() {
    let analysis = run_clean(
        "cat > \"$definition\" <<<\"echo python-build\"\nrun pyenv-install \"$definition\"\n",
    );
    assert_eq!(callees(&analysis), ["cat", "run"]);
    assert!(analysis.facts.calls[0].args.is_empty());
    assert_eq!(analysis.facts.calls[1].args.len(), 2);
}

#[test]
fn heredoc_text_is_not_accepted_as_a_here_string_redirect() {
    let analysis = run_clean("cat <<EOF\nEOF <<<x\nEOF");
    assert_eq!(callees(&analysis), ["cat"]);
}

#[test]
fn the_read_write_redirect_parses() {
    let source = "f() {\n  exec 0<> \"${o}/fake-stdin\"\n  exec 3<>file\n}\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["exec", "exec"]);
    assert!(analysis.facts.calls.iter().all(|c| c.args.is_empty()));
}

#[test]
fn leading_zero_descriptors_and_function_redirects_do_not_own_arguments() {
    let analysis = run_clean(
        "f() { printf x; } >trace <<<text\n( read item ) 0<&0 2>&1 &\npid=$!\nreport \"$pid\"\n",
    );
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["printf", "read", "report"]);
    assert!(analysis.facts.calls.iter().all(|call| call.args.len() == 1));
    let quoted = run_clean("echo '0' >trace\nprintf x 2>\\\n  errors\n");
    assert!(quoted.facts.calls.iter().all(|call| call.args.len() == 1));
    assert_eq!(callees(&quoted), ["echo", "printf"]);
}

#[test]
fn redirections_cannot_take_the_next_command_as_their_destination() {
    for source in [
        "(echo x) 2>\necho next\n",
        "{ echo x; } >   \necho next\n",
        "echo x > # no target\necho next\n",
    ] {
        let analysis = run(source);
        assert!(
            !analysis.timed_out && analysis.parse_error.is_some(),
            "{source}"
        );
    }
}

#[test]
fn backquotes_close_only_the_active_substitution_heredoc() {
    for source in [
        "value=`cat <<END\nbody\nEND`\necho done\n",
        "value=`cat <<-'END'\n\tbody\n\tEND`\necho done\n",
        "value=`cat <<A <<B\nfirst\nA\nsecond\nB`\necho done\n",
        "cat <<'END'\nEND`\nstill text\nEND\necho done\n",
    ] {
        assert_eq!(callees(&run_clean(source)), ["cat", "echo"], "{source}");
    }
    let separate = run_clean("a=`first`\nb=`\n  second`\n");
    assert_eq!(callees(&separate), ["first", "second"]);
    let empty = run_clean("echo ``\nvalue='one'`\n`'two'\nnext\n");
    assert_eq!(callees(&empty), ["echo", "next"]);
    let missing = run("value=`cat <<END\nbody\nEND\n");
    assert!(!missing.timed_out && missing.parse_error.is_some());
}

#[test]
fn a_long_heredoc_delimiter_survives_substitution_state() {
    let end = "d".repeat(1012);
    for source in [
        format!("cat <<{end}\nbody\n{end}\necho after\n"),
        format!("x=`cat <<{end}\nbody\n{end}`\necho after\n"),
    ] {
        assert_eq!(callees(&run_clean(&source)), ["cat", "echo"]);
    }
}

#[test]
fn special_parameter_defaults_preserve_indirection_and_real_substitutions() {
    let analysis = run_clean(concat!(
        "child=${!:-$(lookup)}\n",
        "printf '%s' \"${#:-unknown}\" \"${!child}\" \"${!prefix*}\" \"${!arr[@]}\"\n",
    ));
    assert_eq!(callees(&analysis), ["lookup", "printf"]);
    assert_eq!(analysis.facts.calls[1].args.len(), 5);
    let missing = run("child=${!:-missing\n");
    assert!(!missing.timed_out && missing.parse_error.is_some());
}

#[test]
fn a_multi_chunk_case_pattern_parses_and_preserves_the_command_substitution() {
    let source = concat!(
        "f() {\n",
        "  case \"$(echo x)\" in\n",
        "    *\"Copyright (c) \"*\"Uber\"*) ;;\n",
        "    *\"a b\"*\"c d\") ;;\n",
        "  esac\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(
        callees(&analysis),
        ["echo"],
        "the substitution in the case word is still a call"
    );
}

#[test]
fn separate_quoted_words_in_a_case_pattern_are_invalid() {
    let analysis = run(r#"case x in *"a" "b") ;; esac"#);
    assert!(analysis.parse_error.is_some());
}

#[test]
fn a_case_pattern_with_one_quoted_chunk_still_parses() {
    let analysis = run_clean("case x in *\"a b\"*) ;; esac\ncase x in *\"(c)\") ;; esac\n");
    assert!(
        analysis.facts.calls.is_empty(),
        "quoted case pattern records no calls: {:?}",
        analysis.facts.calls
    );
}

#[test]
fn a_lone_redirected_assignment_in_an_and_list_has_no_callee() {
    let source = "Y=\"a\" && Y+=\" b\" 2>/dev/null\n";
    let analysis = run_clean(source);
    assert!(analysis.facts.calls.is_empty(), "no call: only assignments");
}

#[test]
fn a_redirected_assignment_in_a_function_is_a_write_not_a_command() {
    let analysis = run_clean("f() {\n  Y=\"a\" &&\n  Y+=\" b\" 2>/dev/null\n}\n");
    assert_eq!(function_names(&analysis), ["f"]);
    assert!(analysis.facts.calls.is_empty());
    let names: Vec<_> = analysis.facts.bindings.iter().map(|b| b.name).collect();
    assert_eq!(names, ["Y"]);
    assert_eq!(analysis.facts.bindings[0].last_write_line, 3);
}

#[test]
fn an_assignment_in_a_redirected_group_still_counts_as_a_write() {
    let source = "f() {\n  Y=\"a\" &&\n  { Y+=\" b\"; } 2>/dev/null\n}\n";
    let analysis = run_clean(source);
    let names: Vec<_> = analysis.facts.bindings.iter().map(|b| b.name).collect();
    assert_eq!(names, ["Y"], "one binding, written twice");
    assert_eq!(
        analysis.facts.bindings[0].last_write_line, 3,
        "the redirected `+=` on line 3 is a write to `Y`, not a nameless command"
    );
}

#[test]
fn redirects_distinguish_command_names_from_lone_assignments() {
    let analysis = run_clean("A=1 >f cmd\nx=1 y=2 2>/dev/null\n");
    assert_eq!(callees(&analysis), ["cmd"]);
    for source in [
        "Y=a >f\n",
        "Y=a <<<x\n",
        "Y=a 2>f 3>g\n",
        ">f A=1\n",
        "A=1 >f B=2\n",
        "Y=a >f <<EOF\nx\nEOF\n",
    ] {
        assert!(run_clean(source).facts.calls.is_empty());
    }
}

#[test]
fn equals_keeps_group_openers_in_the_command_word() {
    let analysis = run_clean("A=1 [[=1 true\n{=2 arg\nprintf [[=3 {=4\n");
    assert_eq!(callees(&analysis), ["[[=1", "{=2", "printf"]);
    let [first, second, last] = analysis.facts.calls.as_slice() else {
        panic!("three commands");
    };
    assert_eq!(
        (first.args.len(), second.args.len(), last.args.len()),
        (1, 1, 2)
    );
}

#[test]
fn a_redirected_assignment_ends_at_the_newline() {
    for source in [
        "f() {\n  Y=a >f\n  other\n}\n",
        "f() {\n  Y=a 2>f <<<x\n  other\n}\n",
        "f() {\n  >f Y=a\n  other\n}\n",
    ] {
        let analysis = run_clean(source);
        assert_eq!(callees(&analysis), ["other"], "in:\n{source}");
        let names: Vec<_> = analysis.facts.bindings.iter().map(|b| b.name).collect();
        assert_eq!(names, ["Y"], "the assignment is a write in:\n{source}");
    }
}

#[test]
fn here_strings_after_an_assignment_keep_the_command_name() {
    for source in ["A=1 <<<a cmd", "A=1 <<<a >f cmd"] {
        let analysis = run_clean(source);
        assert_eq!(callees(&analysis), ["cmd"]);
        assert!(analysis.facts.calls[0].args.is_empty());
    }
}

#[test]
fn a_redirect_to_a_word_that_follows_a_bare_word_parses() {
    let analysis = run_clean("echo a<>b\nls 2>/dev/null\n");
    assert_eq!(callees(&analysis), ["echo", "ls"]);
    assert_eq!(
        analysis.facts.calls[0].args.len(),
        1,
        "`a` is the only argument; `<>b` is a redirect"
    );
}

#[test]
fn a_function_with_a_trailing_redirect_or_here_string_still_parses() {
    let analysis = run_clean("f() { :; } >f\ng() { :; } <<<x\n");
    assert_eq!(function_names(&analysis), ["f", "g"]);
}

#[test]
fn a_parameter_expansion_with_a_grouped_pattern_parses() {
    let analysis = run_clean("f() {\n  x=${y/a(b c)/z}\n  x=${y#a(b c)}\n}\n");
    assert_eq!(function_names(&analysis), ["f"]);
    let names: Vec<_> = analysis.facts.bindings.iter().map(|b| b.name).collect();
    assert_eq!(
        names,
        ["x"],
        "the second assignment writes the same binding"
    );
}

#[test]
fn a_process_substitution_parses_as_a_call_argument_source() {
    let analysis = run_clean("diff <(echo a b) <(echo c)\n");
    assert_eq!(callees(&analysis), ["diff", "echo", "echo"]);
}

#[test]
fn a_regex_match_with_grouping_spanning_a_continuation_parses() {
    let analysis = run_clean("[[ $x =~ (a|b)c ]] &&\n  echo y\n");
    assert_eq!(callees(&analysis), ["echo"]);
}

#[test]
fn a_final_literal_dollar_leaves_the_backtick_for_the_active_substitution() {
    let analysis = run_clean("item=`printf abc | grep ab$`\nprintf '%s' \"$item\"\n");
    assert_eq!(callees(&analysis), ["printf", "grep", "printf"]);
    assert_eq!(analysis.facts.calls[1].args.len(), 1);
    let nested = run_clean("echo `echo $(echo `echo $`)`\n");
    assert_eq!(callees(&nested), ["echo", "echo", "echo", "echo"]);
    assert_eq!(nested.facts.calls[0].args.len(), 1);
    let bad = run("item=`printf abc | grep ab$\n");
    assert!(bad.parse_error.is_some() && !bad.timed_out);
}

#[test]
fn a_backtick_substitution_concatenated_with_words_keeps_its_shape() {
    let analysis = run_clean("echo a`b`c\necho a`b` c\n");
    assert_eq!(callees(&analysis), ["echo", "b", "echo", "b"]);
    assert_eq!(analysis.facts.calls[0].args.len(), 1);
    assert_eq!(analysis.facts.calls[2].args.len(), 2);
    let heredoc = run_clean("echo a`cat <<END\ntext\nEND`z\n");
    assert_eq!(callees(&heredoc), ["echo", "cat"]);
    assert_eq!(heredoc.facts.calls[0].args.len(), 1);
}

#[test]
fn a_word_concatenated_backtick_substitution_with_leading_space_stays_one_argument() {
    let analysis = run_clean("echo a` date`\n");
    assert_eq!(callees(&analysis), ["echo", "date"]);
    assert_eq!(
        analysis.facts.calls[0].args.len(),
        1,
        "the word and the substitution are one concatenated argument"
    );
}

#[test]
fn an_assignment_value_concatenated_backtick_substitution_stays_an_assignment() {
    let source = "f() {\n  v=a` b`\n}\n";
    let analysis = run_clean(source);
    let names: Vec<_> = analysis.facts.bindings.iter().map(|b| b.name).collect();
    assert_eq!(names, ["v"], "the value is a concatenation, not a command");
    assert_eq!(callees(&analysis), ["b"]);
}

#[test]
fn a_word_concatenated_backtick_substitution_across_a_newline_stays_one_argument() {
    let analysis = run_clean("echo a`\nb`\n");
    assert_eq!(callees(&analysis), ["echo", "b"]);
    assert_eq!(
        analysis.facts.calls[0].args.len(),
        1,
        "the word and the substitution are one concatenated argument"
    );
}

#[test]
fn three_successive_backtick_pipeline_assignments_stay_separate() {
    fn assert_separate_substitutions(source: &str, expected: &[(&str, Option<&str>)]) {
        let language: tree_sitter::Language = tree_sitter_bash::LANGUAGE.into();
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&language).expect("bash language loads");
        let tree = parser.parse(source, None).expect("parser returns a tree");
        let root = tree.root_node();
        let bytes = source.as_bytes();
        let mut expected = expected.iter();
        let mut cursor = root.walk();
        for node in root.named_children(&mut cursor) {
            if node.kind() != "variable_assignment" {
                continue;
            }
            let &(expected_name, expected_destination) =
                expected.next().expect("unexpected extra assignment");
            let name = node
                .child_by_field_name("name")
                .expect("assignment has a name");
            let name_text = name.utf8_text(bytes).expect("name is utf8");
            assert_eq!(name_text, expected_name, "assignment order in:\n{source}");
            let value = node
                .child_by_field_name("value")
                .expect("assignment has a value");
            assert_eq!(
                value.kind(),
                "command_substitution",
                "`{name_text}` value kind in:\n{source}"
            );
            assert_eq!(
                value.start_position().row,
                value.end_position().row,
                "`{name_text}` value row in:\n{source}"
            );
            assert_eq!(
                bytes.get(value.end_byte() - 1),
                Some(&b'`'),
                "`{name_text}` closing backtick in:\n{source}"
            );
            assert_eq!(
                bytes.get(value.end_byte()),
                Some(&b'\n'),
                "`{name_text}` trailing newline in:\n{source}"
            );
            if let Some(destination) = expected_destination {
                let statement = value
                    .named_child(0)
                    .expect("command_substitution has a statement");
                assert_eq!(
                    statement.kind(),
                    "redirected_statement",
                    "`{name_text}` statement kind in:\n{source}"
                );
                let redirect = statement
                    .child_by_field_name("redirect")
                    .expect("redirected_statement has a redirect");
                assert_eq!(
                    redirect.kind(),
                    "file_redirect",
                    "`{name_text}` redirect kind in:\n{source}"
                );
                assert_eq!(
                    bytes.get(redirect.start_byte()),
                    Some(&b'>'),
                    "`{name_text}` redirect marker in:\n{source}"
                );
                assert_eq!(
                    &bytes[redirect.start_byte() + 1..redirect.end_byte()],
                    destination.as_bytes(),
                    "`{name_text}` redirect span in:\n{source}"
                );
                assert_eq!(
                    redirect.end_byte(),
                    value.end_byte() - 1,
                    "`{name_text}` redirect end in:\n{source}"
                );
                assert!(
                    bytes[..redirect.start_byte()].ends_with(b"cat "),
                    "`{name_text}` redirect after cat in:\n{source}"
                );
                let destination_node = redirect
                    .child_by_field_name("destination")
                    .expect("file_redirect has a destination");
                assert_eq!(
                    destination_node.kind(),
                    "word",
                    "`{name_text}` destination kind in:\n{source}"
                );
                assert_eq!(
                    destination_node
                        .utf8_text(bytes)
                        .expect("destination is utf8"),
                    destination,
                    "`{name_text}` destination in:\n{source}"
                );
            }
        }
        assert_eq!(expected.next(), None, "missing assignment in:\n{source}");
    }
    let positive_source = concat!(
        "out0=`cmd0 a | grep -v x | wc -l | cat`\n",
        "out1=`cmd1 a | grep -v x | wc -l | cat`\n",
        "out2=`cmd2 a | grep -v x | wc -l | cat`\n",
        "printf '%s' \"$out2\"\n",
    );
    let analysis = run_clean(positive_source);
    assert_separate_substitutions(
        positive_source,
        &[("out0", None), ("out1", None), ("out2", None)],
    );
    assert_eq!(
        callees(&analysis),
        [
            "cmd0", "grep", "wc", "cat", "cmd1", "grep", "wc", "cat", "cmd2", "grep", "wc", "cat",
            "printf"
        ]
    );
    let arg_counts: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .map(|call| call.args.len())
        .collect();
    assert_eq!(arg_counts, [1, 2, 1, 0, 1, 2, 1, 0, 1, 2, 1, 0, 2]);
    let neighbor_source = concat!(
        "out0=$`cmd0 a | cat >f0`\n",
        "out1=$`cmd1 a | cat >f1`\n",
        "printf '%s' \"$out1\"\n",
    );
    let neighbor = run_clean(neighbor_source);
    assert_separate_substitutions(
        neighbor_source,
        &[("out0", Some("f0")), ("out1", Some("f1"))],
    );
    assert_eq!(callees(&neighbor), ["cmd0", "cat", "cmd1", "cat", "printf"]);
    assert_eq!(
        neighbor.facts.calls[0].args.len(),
        1,
        "`a` is cmd0's only argument"
    );
    assert!(
        neighbor.facts.calls[1].args.is_empty(),
        "f0 is cat's redirection target, not an argument"
    );
    assert_eq!(
        neighbor.facts.calls[2].args.len(),
        1,
        "`a` is cmd1's only argument"
    );
    assert!(
        neighbor.facts.calls[3].args.is_empty(),
        "f1 is cat's redirection target, not an argument"
    );
    for source in [
        "out0=`cmd0 a | grep -v x | wc -l | cat\n",
        "out0=$`cmd0 a | grep -v x | wc -l | cat\n",
    ] {
        let truncated = run(source);
        assert!(
            truncated.parse_error.is_some() && !truncated.timed_out,
            "{source}"
        );
    }
}

#[test]
fn a_base_prefix_with_an_unbraced_variable_preserves_bindings() {
    let source = "f() {\n  h=ff\n  x=$((16#$h))\n  echo 16#$h $((16#ff)) 16#${h}\n}\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    let names: Vec<_> = analysis.facts.bindings.iter().map(|b| b.name).collect();
    assert_eq!(names, ["h", "x"]);
}

#[test]
fn a_bare_base_prefix_does_not_swallow_the_next_command() {
    let analysis = run_known_gap("cmd=\"echo second\"; echo 16#\n$cmd");
    assert_eq!(callees(&analysis), ["echo", "$cmd"]);
}

#[test]
fn a_continued_double_equals_argument_keeps_the_following_call() {
    let source = concat!(
        "f() {\n",
        "  (echo == a\\\n==)\n",
        "  echo \"== Deleting range [$key, $end_key) from $f\"\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["echo", "echo"]);
}

#[test]
fn a_bare_double_equals_before_a_later_closer_remains_a_gap() {
    run_known_gap(concat!(
        "f() {\n",
        "  echo == Loading $f\n",
        "  echo \"== Deleting range [$key, $end_key) from $f\"\n",
        "}\n",
    ));
}

#[test]
fn a_double_equals_test_argument_keeps_its_shape() {
    let analysis = run_clean("test $a == b* && x\n[[ $x =~ a(b c) ]]\n");
    assert_eq!(callees(&analysis), ["test", "x"]);
}

#[test]
fn an_unterminated_if_still_reports_a_parse_error() {
    let analysis = run("if true; then\n  echo x\n");
    let pos = analysis.parse_error.expect("a missing `fi` must not parse");
    assert!(pos.line >= 1, "unterminated if reports a line: {pos:?}");
}

#[test]
fn an_unterminated_function_body_with_a_redirect_still_reports_a_parse_error() {
    let analysis = run("f() {\n  tee -a $c >/dev/null <<<\"x\"\n");
    assert!(
        analysis.parse_error.is_some(),
        "a missing closing brace must not parse"
    );
}

#[test]
fn arithmetic_concatenation_retains_only_the_expanded_commands() {
    for source in [
        "value=$(( 1$(printf 2) ))\n",
        "value=$(( $(printf 1)2 ))\n",
        "value=$((0x1$(printf f)))\n",
        "value=$((1`printf 2`))\n",
        "value=$((16#$(printf ff)))\n",
    ] {
        assert_eq!(callees(&run_clean(source)), ["printf"], "{source}");
    }
    for source in [
        "value=$((1 $(printf 2)))\n",
        "value=$((1$(printf 2))\n",
        "value=$((16# $(printf ff)))\n",
    ] {
        let bad = run(source);
        assert!(bad.parse_error.is_some() && !bad.timed_out, "{source}");
    }
}

#[test]
fn a_broken_arithmetic_expansion_with_a_base_prefix_still_reports_a_parse_error() {
    let analysis = run("x=$((16#$h\n");
    assert!(
        analysis.parse_error.is_some(),
        "an unclosed `$((` must not parse"
    );
}

#[test]
fn a_for_loop_without_an_in_list_parses_in_an_if_branch() {
    let source =
        "f() {\n  if [ -n \"$tty\" ]; then\n    for arg do\n      shift\n    done\n  fi\n}\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["shift"], "the loop body is a call");
}

#[test]
fn a_for_loop_without_an_in_list_with_do_on_the_next_line_parses() {
    let analysis = run_clean("for arg\ndo\n  echo \"$arg\"\ndone\n");
    assert_eq!(callees(&analysis), ["echo"]);
}

#[test]
fn a_parameter_alternate_with_a_closing_paren_after_an_expansion_parses() {
    let source = "f() {\n  echo \"$1${2:+ (from $2)}\"\n  return 1\n}\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["echo", "return"]);
}

#[test]
fn a_case_pattern_with_a_leading_glob_and_a_quoted_space_parses() {
    let analysis = run_clean("case \"$remotes\" in\n?*' '?*)\n  echo y\n  ;;\nesac\n");
    assert_eq!(callees(&analysis), ["echo"], "the arm body is a call");
}

#[test]
fn a_case_pattern_with_an_escaped_single_quote_parses() {
    let analysis = run_clean("case x in\n*\\'*) echo y ;;\nesac\n");
    assert_eq!(callees(&analysis), ["echo"]);
}

fn assert_variable_calls(source: &str, expected: &[(&str, &[&str])]) {
    let analysis = run_clean(source);
    let calls = &analysis.facts.calls;
    assert_eq!(calls.len(), expected.len(), "{source}: {calls:?}");
    for (call, &(callee, args)) in calls.iter().zip(expected) {
        assert_eq!(call.callee, callee, "{source}");
        assert_eq!(call.args.len(), args.len(), "{source}: {call:?}");
        for (arg, &name) in call.args.iter().zip(args) {
            assert_eq!(arg.shape, ArgShape::Ident(name), "{source}: {callee}");
        }
    }
}

#[test]
fn arithmetic_in_parameter_defaults_and_heredocs_keeps_only_real_substitution_calls() {
    assert_variable_calls(r#"v="${v:-$((a + 1))}""#, &[]);
    assert_variable_calls("v=${v:-$(($(f) / 100))}", &[("f", &[])]);
    assert_variable_calls("cat <<E\n<port>$((x + 1))</port>\nE", &[("cat", &[])]);
}

#[test]
fn adjacent_subshells_preserve_commands_and_argument_boundaries() {
    for (source, expected) in [
        (
            "value=$((printf foo) | cat)",
            &[("printf", 1), ("cat", 0)][..],
        ),
        (
            "result=$((printf x | sed 's/x/y/') | tr y z)",
            &[("printf", 1), ("sed", 1), ("tr", 2)],
        ),
        (
            r#"value=$((printf "a ) b") 2>/dev/null | cat >"$dest")"#,
            &[("printf", 1), ("cat", 0)],
        ),
        ("((printf ok) || (echo x)) &", &[("printf", 1), ("echo", 1)]),
        ("v=$(((1)) && echo done)", &[("echo", 1)]),
    ] {
        let analysis = run_clean(source);
        let calls: Vec<_> = analysis
            .facts
            .calls
            .iter()
            .map(|call| (call.callee, call.args.len()))
            .collect();
        assert_eq!(calls, expected, "{source}");
    }
}

#[test]
fn grouped_substitutions_need_a_real_command_boundary() {
    for source in [
        "v=$((case a in (a) echo found;; esac) | cat)",
        "v=$( (case a in a) echo found;; esac) | cat)",
        "((case a in a) echo found;; esac) | cat)",
    ] {
        assert_eq!(callees(&run_clean(source)), ["echo", "cat"]);
    }
    for source in [
        "v=$((case a in a) echo found;; esac) | cat)",
        "v=$((echo 1 # )\n) | cat)",
        "v=$((printf foo))",
    ] {
        assert!(run(source).parse_error.is_some(), "{source}");
    }
}

#[test]
fn ansi_quoted_parentheses_do_not_end_nested_arithmetic() {
    let source = r#"x=$(( $(printf $'a\')b' | wc -c) + 1 ))"#;
    let analysis = run_clean(source);
    assert_eq!(callees(&analysis), ["printf", "wc"]);
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_bash::LANGUAGE.into())
        .unwrap();
    let tree = parser.parse(source, None).unwrap();
    let assignment = tree.root_node().named_child(0).unwrap();
    assert_eq!(
        assignment.child_by_field_name("value").unwrap().kind(),
        "arithmetic_expansion"
    );
}

#[test]
fn arithmetic_closing_pairs_do_not_create_commands() {
    for source in [
        "x=$(( (a+b) * 2 ))",
        "x=$((a | b))",
        "x=$(( ))",
        "((i += 1))",
        "x=$((1 + 2)\\\n)",
    ] {
        assert!(run_clean(source).facts.calls.is_empty(), "{source}");
    }
    for source in [
        "value=$((printf foo) | )",
        "value=$((printf foo) | cat",
        "x=$((a + * b))",
    ] {
        assert!(run(source).parse_error.is_some(), "{source}");
    }
}

#[test]
fn a_pid_suffix_stays_in_its_word_before_whitespace_or_a_continued_or_list() {
    assert_variable_calls("v=$a/dir-$$", &[]);
    assert_variable_calls("v=$a/file.$$ \\\n  || :", &[(":", &[])]);

    let analysis = run_clean("echo $a/dir-$$ $tail");
    assert_eq!(callees(&analysis), ["echo"]);
    let args = &analysis.facts.calls[0].args;
    assert_eq!(args.len(), 2);
    assert!(matches!(args[0].shape, ArgShape::Concat { .. }));
    assert_eq!(args[1].shape, ArgShape::Ident("tail"));
}

#[test]
fn regex_suffixes_and_continued_conditions_do_not_introduce_calls() {
    assert_variable_calls(r#"[[ "$a" =~ $regex\.[0-9]+ ]]"#, &[]);
    let source = "if [[ \"$a\" == yes || \\\n \"$b\" == yes \\\n ]]; then :; fi";
    assert_variable_calls(source, &[(":", &[])]);
}

#[test]
fn a_continued_comparison_keeps_the_closing_brackets_at_column_zero() {
    for source in [
        "[[ \"$a\" == \"true\" \\\n]]",
        "[[ $a = x \\\n]]",
        "\\\n[[ $a == x \\\n]]",
        "[[ $a = x \\\n\\\n]]",
        "[[ $a == x\\\n ]]",
        "[[ $a == x \\\n  ]]",
        "[ \"$a\" = yes \\\n]",
        "[[ -f \"$file\" \\\n]]",
        "[[ $a -eq -1 \\\n]]",
    ] {
        assert_variable_calls(source, &[]);
    }
    assert_variable_calls(
        "if [[ \\\n$a == true || \\\n$b = yes \\\n]]; then send $a; fi",
        &[("send", &["a"])],
    );
    let analysis = run_clean("[[ $a == x \\\n]] && printf ok");
    assert_eq!(callees(&analysis), ["printf"]);
    assert_eq!(analysis.facts.calls[0].args.len(), 1);
    let analysis = run_clean("echo \"a\"\\\n]]");
    assert_eq!(callees(&analysis), ["echo"]);
    assert_eq!(analysis.facts.calls[0].args.len(), 1);
    for source in ["[[ $a = x \\\n]", "[[ $a = x \\\n]]more"] {
        run_known_gap(source);
    }
}

#[test]
fn equality_operands_preserve_command_substitutions_in_both_test_forms() {
    for source in [
        r#"[ "." = `dirname $0` ] && main "$@""#,
        r#"[ "." = $(dirname "$0") ] && main "$@""#,
        r#"[[ . = `dirname $0` ]] && main "$@""#,
        r#"[[ . = $(dirname "$0") ]] && main "$@""#,
    ] {
        let analysis = run_clean(source);
        assert_eq!(callees(&analysis), ["dirname", "main"], "{source}");
        assert_eq!(analysis.facts.calls[0].args.len(), 1, "{source}");
    }
    assert_variable_calls("[[ . = '`dirname $0`' ]]", &[]);
}

#[test]
fn conditional_and_case_patterns_do_not_turn_word_fragments_into_calls() {
    for source in [
        "[[ a && b = *c* && d ]]",
        "[[ $cur = -* && $cmd != exec ]]",
        "[[ $a = 'x.y' && $b = c ]]",
        r#"[[ $x == *["$b"] ]]"#,
        r#"[[ $v == *"a"$'\n'*"b" ]]"#,
        r#"[[ $a =~ ^.*"p q" ]]"#,
        r#"case $v in --"$p"_s=*) ;; esac"#,
        r#"case $v in *"a"*"b") ;; esac"#,
        r"case $x in (*\]) ;; esac",
    ] {
        assert!(run_clean(source).facts.calls.is_empty(), "{source}");
    }
}

#[test]
fn parameter_and_arithmetic_operators_do_not_start_commands() {
    for source in [
        r#"p="${q:-[\"a\"]}""#,
        "a=${b:-c;d}",
        "p=${q:${#q}<2?0:-2}",
        "x=$(( ${v}0 ))",
        "x=$[1+$[2]]",
        "((0x$v>>1))",
    ] {
        assert!(run_clean(source).facts.calls.is_empty(), "{source}");
    }
}

#[test]
fn shell_words_and_substitutions_preserve_argument_boundaries() {
    for (source, callee, argc) in [
        ("echo a$//b", "echo", 1),
        (r#"echo "${a:$b:1}""#, "echo", 1),
        (r#"echo "${*:$#}""#, "echo", 1),
        (r#"echo "${u//'a/b'/c}""#, "echo", 1),
        ("echo `#note`", "echo", 1),
        ("cmd arg \\", "cmd", 2),
        ("x=$(((1)) && echo a)", "echo", 1),
        ("(printf x) <<< y", "printf", 1),
    ] {
        let analysis = run_clean(source);
        assert_eq!(callees(&analysis), [callee], "{source}");
        assert_eq!(analysis.facts.calls[0].args.len(), argc, "{source}");
    }
}

#[test]
fn an_escaped_newline_continues_arguments_but_a_backslash_at_eof_is_a_word() {
    let analysis = run_clean("printf \\\n\\alias \\\n  a\\ b\ncmd \\");
    assert_eq!(callees(&analysis), ["printf", "cmd"]);
    let calls = &analysis.facts.calls;
    assert_eq!(calls[0].args.len(), 2);
    assert_eq!(calls[0].args[0].start_line, 2);
    assert_eq!(calls[0].args[1].start_line, 3);
    assert_eq!(calls[1].args.len(), 1);
    assert_eq!(calls[1].args[0].shape, ArgShape::Str { longest_static: 1 });
}

#[test]
fn a_backslash_at_eof_joins_only_an_adjacent_word() {
    for (source, argc) in [("cmd abc\\", 1), ("cmd abc \\", 2), ("cmd abc \\\n", 1)] {
        let analysis = run_clean(source);
        assert_eq!(callees(&analysis), ["cmd"], "{source:?}");
        assert_eq!(analysis.facts.calls[0].args.len(), argc, "{source:?}");
    }

    let analysis = run_clean("cmd $variable\\");
    assert_eq!(callees(&analysis), ["cmd"]);
    let args = &analysis.facts.calls[0].args;
    assert_eq!(args.len(), 1);
    assert_eq!(args[0].shape, ArgShape::Concat { longest_static: 1 });
}

#[test]
fn control_flow_and_redirects_keep_only_their_body_commands() {
    assert_variable_calls(r"if [ a \< b ]; then c; fi", &[("c", &[])]);
    assert_variable_calls("for ((i=0; i<=opts[0]; i++)); do :; done", &[(":", &[])]);
    assert_variable_calls(
        "{ { true; } | { true; } } 2>&1",
        &[("true", &[]), ("true", &[])],
    );
    assert_variable_calls(
        "{ { send $left; } | { recv $right; } } 2>&1",
        &[("send", &["left"]), ("recv", &["right"])],
    );
}

#[test]
fn readonly_function_operands_are_not_definitions_or_invocations() {
    let analysis = run_clean("readonly -f a::b");
    assert!(analysis.facts.functions.is_empty());
    assert!(analysis.facts.calls.is_empty());
}

#[test]
fn incomplete_patterns_expansions_and_redirects_still_report_parse_errors() {
    for source in [
        "[[ a && b = *c* &&",
        r#"[[ $a =~ ^.*"p q ]]"#,
        r#"case $v in --"$p"_s=* ;; esac"#,
        "a=${b:-c;d",
        "x=$(((1)) && echo a",
        "for ((i=0; i<=opts[0]; i++)); do :;",
        "echo `#note",
        "(printf x) <<<",
    ] {
        assert!(run(source).parse_error.is_some(), "{source}");
    }
}

#[test]
fn continued_and_quoted_empty_heredoc_words_end_at_their_logical_delimiter() {
    for source in [
        "cat <<EO\\\nF\nbody\nEOF\necho after\n",
        "cat <<EOF\n\nEOF\necho after\n",
        "cat <<''\n\necho after\n",
        "cat <<\"\"   \n\necho after\n",
        "cat <<''\n$(ignored)\n\necho after\n",
        "cat <<\"\"\nprintf $(ignored)\n\necho after\n",
    ] {
        assert_eq!(callees(&run_clean(source)), ["cat", "echo"], "{source}");
    }
}

#[test]
fn an_unquoted_unicode_heredoc_expands_substitutions_past_a_low_byte_match() {
    assert_variable_calls(
        "cat <<終\nB\nprintf $(visible $own)\n終\necho $after\n",
        &[("cat", &[]), ("visible", &["own"]), ("echo", &["after"])],
    );
}

#[test]
fn a_heredoc_delimiter_prefix_does_not_swallow_the_dollar_of_a_substitution() {
    assert_variable_calls(
        "cat <<Å$\nÅ$(visible $own)\nÅ$\necho $after\n",
        &[("cat", &[]), ("visible", &["own"]), ("echo", &["after"])],
    );
    assert_variable_calls(
        "cat <<'Å$'\nÅ$(visible $own)\nÅ$\necho $after\n",
        &[("cat", &[]), ("echo", &["after"])],
    );
}

#[test]
fn quoted_and_escaped_unicode_heredocs_keep_lookalikes_and_substitutions_literal() {
    for source in [
        "cat <<\"ÅÄ\"\nA\u{30a}Ä\nprintf $(ignored)\nÅÄ\necho $after\n",
        "cat <<\\𝄞\n𝄢\nprintf $(ignored)\n𝄞\necho $after\n",
    ] {
        assert_variable_calls(source, &[("cat", &[]), ("echo", &["after"])]);
    }
}

#[test]
fn queued_unicode_heredocs_match_only_the_active_delimiter_and_keep_its_quoting() {
    let source = concat!(
        "cat <<'終' $left & cat <<ÅÄ $right\n",
        "ÅÄ\n$(ignored)\n終\n",
        "終\n$(visible $own)\nÅÄ\n",
        "echo $after\n",
    );
    assert_variable_calls(
        source,
        &[
            ("cat", &["left"]),
            ("cat", &["right"]),
            ("visible", &["own"]),
            ("echo", &["after"]),
        ],
    );
}

#[test]
fn a_missing_heredoc_word_cannot_use_a_blank_line_or_the_next_command() {
    for source in ["cat <<\n\necho after\n", "cat <<\necho\nbody\necho\n"] {
        assert!(run(source).parse_error.is_some(), "{source}");
    }
}

#[test]
fn each_file_redirect_in_a_heredoc_opener_takes_only_its_own_destination() {
    assert_variable_calls(
        "cat <<E $left >$out $middle 2>$err $right && echo $own\nbody\nE\nprintf $after\n",
        &[
            ("cat", &["left", "middle", "right"]),
            ("echo", &["own"]),
            ("printf", &["after"]),
        ],
    );
}

#[test]
fn a_redirect_in_a_heredoc_pipeline_keeps_arguments_on_the_receiving_command() {
    assert_variable_calls(
        "cat <<E | logger $msg >out $tag\nbody\nE\n",
        &[("cat", &[]), ("logger", &["msg", "tag"])],
    );
}

#[test]
fn ordinary_redirects_preserve_argument_order_and_exclude_their_destinations() {
    assert_variable_calls(
        "logger $msg >$out $tag 2>$err $tail\n",
        &[("logger", &["msg", "tag", "tail"])],
    );
}

#[test]
fn heredoc_arguments_keep_source_order_across_redirects_and_belong_only_to_the_opener() {
    for opener in [
        "cat $first <<E $last >out",
        "cat $first <<E >out $last",
        "cat $first <<E >out $last 2>err",
    ] {
        let source = format!("{opener}\nbody\nE\necho $after\n");
        assert_variable_calls(
            &source,
            &[("cat", &["first", "last"]), ("echo", &["after"])],
        );
    }
    for source in [
        "cat <<E $arg && echo $right\nbody\nE\nprintf $after\n",
        "cat <<E $arg &&\nbody\nE\necho $right\nprintf $after\n",
        "cat <<E $arg >out && echo $right\nbody\nE\nprintf $after\n",
    ] {
        assert_variable_calls(
            source,
            &[
                ("cat", &["arg"]),
                ("echo", &["right"]),
                ("printf", &["after"]),
            ],
        );
    }
}

#[test]
fn same_line_heredocs_read_bodies_in_opener_order_with_independent_quoting() {
    let analysis = run_clean("cat <<A & cat <<B\nbodyA\nA\nbodyB\nB\necho after\n");
    assert_eq!(callees(&analysis), ["cat", "cat", "echo"]);

    for source in [
        "cat <<'A' $left & cat <<B $right\n$(ignored)\nA\n$(visible $own)\nB\necho $after\n",
        "cat <<A $left & cat <<'B' $right\n$(visible $own)\nA\n$(ignored)\nB\necho $after\n",
        "cat <<'A' $left && cat <<B $right\n$(ignored)\nA\n$(visible $own)\nB\necho $after\n",
    ] {
        assert_variable_calls(
            source,
            &[
                ("cat", &["left"]),
                ("cat", &["right"]),
                ("visible", &["own"]),
                ("echo", &["after"]),
            ],
        );
    }
}

#[test]
fn a_heredoc_in_a_body_substitution_restores_the_outer_body() {
    let source = concat!(
        "cat <<OUT\n",
        "$(inner $own <<'IN'\n$(ignored)\nIN\n)\n",
        "still body $(visible $outer)\nOUT\necho $after\n",
    );
    assert_variable_calls(
        source,
        &[
            ("cat", &[]),
            ("inner", &["own"]),
            ("visible", &["outer"]),
            ("echo", &["after"]),
        ],
    );
}

#[test]
fn backgrounded_heredocs_keep_the_body_literal_and_end_at_the_delimiter() {
    for source in ["cat <<'E' &\nbody\nE\n", "cat >f <<'E' &\nbody\nE\n"] {
        assert_eq!(callees(&run_clean(source)), ["cat"], "{source}");
    }

    let analysis = run_clean("cat <<'E' >f &\nbody $(ignored)\nE\necho ok\n");
    assert_eq!(callees(&analysis), ["cat", "echo"]);
}

#[test]
fn a_heredoc_list_keeps_commands_before_and_after_the_body_separate() {
    for source in [
        "cat <<'E' & echo hi\n$(ignored)\nE\nprintf done\n",
        "cat <<E&echo hi\nbody\nE\nprintf done\n",
        "cat <<E;echo hi\nbody\nE\nprintf done\n",
        "cat <<E >out & echo hi\nbody\nE\nprintf done\n",
        "cat <<E && echo hi &\nbody\nE\nprintf done\n",
    ] {
        let analysis = run_clean(source);
        assert_eq!(callees(&analysis), ["cat", "echo", "printf"], "{source}");
        assert!(analysis.facts.calls[0].args.is_empty(), "{source}");
        assert_eq!(analysis.facts.calls[1].args.len(), 1, "{source}");
        assert_eq!(analysis.facts.calls[2].args.len(), 1, "{source}");
    }

    let analysis = run_clean("cat <<E & echo first & printf second\nbody\nE\nwait\n");
    assert_eq!(callees(&analysis), ["cat", "echo", "printf", "wait"]);
}

#[test]
fn quoted_and_escaped_list_separators_stay_in_the_heredoc_delimiter() {
    for source in [
        "cat <<'A&B' & echo hi\n$(ignored)\nA&B\n",
        "cat <<\"A;B\" ; echo hi\n$(ignored)\nA;B\n",
        "cat <<A\\&B & echo hi\n$(ignored)\nA&B\n",
        "cat <<A\\;B ; echo hi\n$(ignored)\nA;B\n",
    ] {
        assert_eq!(callees(&run_clean(source)), ["cat", "echo"], "{source}");
    }
}

#[test]
fn a_heredoc_list_rejects_doubled_separators() {
    for source in ["cat <<E & &\nbody\nE\n", "cat <<E ; ;\nbody\nE\n"] {
        assert!(run(source).parse_error.is_some(), "{source}");
    }
}

#[test]
fn a_heredoc_operator_right_side_after_the_body_is_not_read_from_the_body() {
    let analysis = run_clean("cat >f <<\\EOF &&\nx\nEOF\necho z\n");
    assert_eq!(
        callees(&analysis),
        ["cat", "echo"],
        "`x` is heredoc text, not a command"
    );
}

#[test]
fn a_heredoc_operator_with_a_brace_body_is_not_a_group() {
    let analysis = run_clean("cat >f <<\\EOF ||\n{\n}\nEOF\ndie x\n");
    assert_eq!(
        callees(&analysis),
        ["cat", "die"],
        "the brace line is heredoc text, not a group"
    );
}

#[test]
fn a_heredoc_operator_needs_a_command_after_the_delimiter() {
    for source in [
        "cat >f <<EOF &&\nbody\nEOF",
        "cat <<\\EOF >f ||\nbody\nEOF\n# comment\n",
        "f() {\n  cat <<EOF &&\nbody\nEOF\n}\n",
        "cat <<E && echo hi &&\nbody\nE\n",
    ] {
        assert!(
            run(source).parse_error.is_some(),
            "dangling operator in:\n{source}"
        );
    }
}

#[test]
fn a_same_line_heredoc_operator_chain_keeps_its_right_side() {
    let analysis = run_clean("cat <<EOF && echo a && echo b\nx\nEOF\n");
    assert_eq!(callees(&analysis), ["cat", "echo", "echo"]);
}

#[test]
fn a_trailing_operator_in_a_heredoc_chain_resumes_after_the_body() {
    assert_variable_calls(
        "cat <<E && echo $hi &&\nbody\nE\necho $right\nprintf $after\n",
        &[
            ("cat", &[]),
            ("echo", &["hi"]),
            ("echo", &["right"]),
            ("printf", &["after"]),
        ],
    );
}

#[test]
fn a_here_string_without_a_word_still_reports_a_parse_error() {
    for source in [
        "cat >f <<<\n",
        "cat >f <<<\nother\n",
        "cat >f <<< # missing\nother\n",
    ] {
        let analysis = run(source);
        assert!(
            analysis.parse_error.is_some(),
            "`<<<` needs a word in:\n{source}"
        );
    }
}

#[test]
fn negated_case_alternatives_and_following_branch_keep_their_commands() {
    let source = concat!(
        "if ! case \"$value\" in\n",
        "  one) printf '%s\\n' one ;;\n",
        "  *) false ;;\n",
        "esac; then\n",
        "  printf '%s\\n' failed\n",
        "fi\n",
    );
    let analysis = run_clean(source);
    assert_eq!(callees(&analysis), ["printf", "false", "printf"]);
    let arg_counts: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .map(|call| call.args.len())
        .collect();
    assert_eq!(arg_counts, [2, 0, 2]);
    run_known_gap(concat!(
        "if ! case \"$value\" in\n",
        "  one) true ;;\n",
        "then\n",
        "  :\n",
        "fi\n",
    ));
}

#[test]
fn test_dash_operand_does_not_consume_the_closing_bracket() {
    for source in [
        "check() { [ \"$value\" = - ] || printf '%s\\n' \"$value\"; }\n",
        "check() { [[ \"$value\" = - ]] || printf '%s\\n' \"$value\"; }\n",
        "check() { [ \"$value\" = '-' ] || printf '%s\\n' \"$value\"; }\n",
    ] {
        let analysis = run_clean(source);
        assert_eq!(function_names(&analysis), ["check"], "{source}");
        assert_eq!(callees(&analysis), ["printf"], "{source}");
        assert_eq!(analysis.facts.calls[0].args.len(), 2, "{source}");
    }
    for (source, argc) in [
        ("check() { printf -- \"%s\" \"$value\"; }\n", 3),
        ("check() { printf -v dest \"%s\" \"$value\"; }\n", 4),
    ] {
        let analysis = run_clean(source);
        assert_eq!(function_names(&analysis), ["check"], "{source}");
        assert_eq!(callees(&analysis), ["printf"], "{source}");
        assert_eq!(analysis.facts.calls[0].args.len(), argc, "{source}");
        assert_eq!(
            analysis.facts.calls[0].args[0].shape,
            ArgShape::Str { longest_static: 2 },
            "{source}"
        );
    }
    let source = "check() { [[ \"$value\" -eq -1 ]] || echo no; }\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["check"]);
    assert_eq!(callees(&analysis), ["echo"]);
    let language: tree_sitter::Language = tree_sitter_bash::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("bash language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    let mut stack = vec![root];
    let binary = loop {
        let node = stack.pop().expect("a binary_expression node exists");
        if node.kind() == "binary_expression" {
            break node;
        }
        for i in (0..node.child_count()).rev() {
            if let Some(child) = node.child(i) {
                stack.push(child);
            }
        }
    };
    let right = binary
        .child_by_field_name("right")
        .expect("comparator has a right operand");
    assert_eq!(right.kind(), "unary_expression");
    assert_eq!(
        right
            .utf8_text(source.as_bytes())
            .expect("right operand is utf8"),
        "-1"
    );
    run_known_gap("check() { [[ \"$value\" == ]] && :; }\n");
}

#[test]
fn negated_case_compound_alternatives_keep_their_calls() {
    let analysis = run_clean("! define() { printf inner; }\n");
    assert_eq!(function_names(&analysis), ["define"]);
    assert_eq!(callees(&analysis), ["printf"]);

    let analysis = run_clean("! { printf grouped; }\n");
    assert_eq!(callees(&analysis), ["printf"]);

    let analysis = run_clean("check() {\n  ! if true; then printf branch; fi\n}\n");
    assert_eq!(function_names(&analysis), ["check"]);
    assert_eq!(callees(&analysis), ["true", "printf"]);

    let analysis = run_clean("! while false; do printf loop; done\n");
    assert_eq!(callees(&analysis), ["false", "printf"]);

    let analysis = run_clean("! for _ in a; do printf each; done\n");
    assert_eq!(callees(&analysis), ["printf"]);

    let analysis = run_clean("! for ((i = 0; i < 1; i++)); do printf counted; done\n");
    assert_eq!(callees(&analysis), ["printf"]);

    let analysis = run_clean("check() { ! ((value > 0)) || printf no; }\n");
    assert_eq!(function_names(&analysis), ["check"]);
    assert_eq!(callees(&analysis), ["printf"]);

    let analysis = run_clean("if ! { printf x; }; then printf y; fi\n");
    assert_eq!(callees(&analysis), ["printf", "printf"]);
    run_clean("! (( ))\n");
}

#[test]
fn test_dash_operand_standalone_minus_stays_a_word() {
    for source in [
        "check() { [[ - ]] || printf no; }\n",
        "check() { [[ -a - ]] || printf no; }\n",
        "check() { [[ -n - ]] || printf no; }\n",
        "check() { [[ 1 -eq - ]] || printf no; }\n",
        "check() { [[ - -eq 1 ]] || printf no; }\n",
        "check() { [[ - && - ]] || printf no; }\n",
        "check() { [[ -l ]] || printf no; }\n",
        "check() { [[ -abc ]] || printf no; }\n",
        "check() { [[ -1 ]] || printf no; }\n",
        "check() { [ - - ] || printf no; }\n",
        "check() { [ -n ] || printf no; }\n",
        "check() { [[ \"$value\" -eq -1 ]] || printf no; }\n",
        "check() { [[ -n foo$ ]] || printf no; }\n",
        "check() { [[ foo$ == x ]] || printf no; }\n",
        "check() { [[ -n $ ]] || printf no; }\n",
        "check() { [[ $x == $ ]] || printf no; }\n",
        "check() { [[ -n ${x}$ ]] || printf no; }\n",
        "check() { [[ $x = a$b$ ]] || printf no; }\n",
        "check() { [[ $x = \"$b\"$ ]] || printf no; }\n",
        "check() { [[ $x =~ ^foo$ ]] || printf no; }\n",
        "check() { [[ -n ${x} ]] || printf no; }\n",
        "check() { [[ -n a$z ]] || printf no; }\n",
    ] {
        let analysis = run_clean(source);
        assert_eq!(function_names(&analysis), ["check"], "{source}");
        assert_eq!(callees(&analysis), ["printf"], "{source}");
    }
    for source in ["[[ $x = foo$\n", "[[ -n foo$ && ]]\n"] {
        run_known_gap(source);
    }
}

#[test]
fn test_dash_operand_rejects_second_dash_and_bare_unary_operators() {
    for source in [
        "check() { [[ - - ]] || printf no; }\n",
        "check() { [[ + - ]] || printf no; }\n",
        "check() { [[ ~ - ]] || printf no; }\n",
        "check() { [[ -- - ]] || printf no; }\n",
        "check() { [[ - -- ]] || printf no; }\n",
        "check() { [[ - + ]] || printf no; }\n",
        "check() { [[ -n ]] || printf no; }\n",
        "check() { [[ -v ]] || printf no; }\n",
        "check() { [[ -x ]] || printf no; }\n",
        "check() { [[ -z ]] || printf no; }\n",
    ] {
        run_known_gap(source);
    }
}

#[test]
fn test_dash_operand_binary_spellings_alone_are_words() {
    for op in [
        "-eq", "-ne", "-lt", "-le", "-gt", "-ge", "-ef", "-nt", "-ot",
    ] {
        run_clean(&format!("[[ {op} ]]\n"));
        run_clean(&format!("[[ \"$arg\" {op} \"$file\" ]]\n"));
        run_known_gap(&format!("[[ {op} \"$arg\" ]]\n"));
    }
    for source in [
        "[[ ! -eq ]]\n",
        "[[ -eq -eq -eq ]]\n",
        "[[ -eq == -ne ]]\n",
        "[[ a>=b ]]\n",
    ] {
        run_clean(source);
    }
    for source in [
        "[[ -eq x ]]\n",
        "[[ 1 -eq ]]\n",
        "[[ a >= b ]]\n",
        "[[ x <= y ]]\n",
        "[[ x <> y ]]\n",
        "[[ 1 + 2 ]]\n",
    ] {
        run_known_gap(source);
    }
}

#[test]
fn test_dash_operand_unary_spellings_are_not_binary_operators() {
    for op in [
        "-a", "-b", "-c", "-d", "-e", "-f", "-g", "-h", "-k", "-n", "-o", "-p", "-r", "-s", "-t",
        "-u", "-v", "-w", "-x", "-z", "-G", "-L", "-N", "-O", "-R", "-S",
    ] {
        run_clean(&format!("[[ {op} \"$arg\" ]]\n"));
        run_known_gap(&format!("[[ \"$arg\" {op} \"$file\" ]]\n"));
    }
    for source in [
        "[[ -n -z ]]\n",
        "[[ -n -1 ]]\n",
        "[[ -n -- ]]\n",
        "[[ -n -eq ]]\n",
        "[[ -z -z ]]\n",
        "[[ -e -a ]]\n",
        "[[ x = -v ]]\n",
    ] {
        run_clean(source);
    }
    for source in [
        "[[ -z = -n ]]\n",
        "[[ \"$arg\" -abc \"$file\" ]]\n",
        "[[ \"$arg\" -l \"$file\" ]]\n",
    ] {
        run_known_gap(source);
    }
}

#[test]
fn test_dash_operand_grouped_comparisons_are_rejected() {
    for source in [
        "[[ -z \"$x\" || ( $x == -n && $y != -1 ) ]]\n",
        "[[ ! ( $x -lt 5 && $y -gt 2 ) ]]\n",
        "[[ ( a == x ) || ( b != y ) ]]\n",
        "[[ ( - ) ]]\n",
        "[[ !( -n $x ) ]]\n",
    ] {
        run_clean(source);
    }
    for source in [
        "[[ ( a ) == a ]]\n",
        "[[ a == ( b ) ]]\n",
        "[[ a -lt ( b ) ]]\n",
        "[[ -n ( a ) ]]\n",
    ] {
        run_known_gap(source);
    }
}

#[test]
fn test_dash_operand_chained_comparisons_and_boolean_groups() {
    for source in [
        "[[ $a && $b || ! $c ]]\n",
        "[[ -a \"$arg\" && -b \"$arg\" ]]\n",
        "[[ -f \"$f\" && -r \"$f\" ]]\n",
        "[[ 1 -eq -2 && 2 == 3 ]]\n",
        "[[ ! a == x ]]\n",
    ] {
        run_clean(source);
    }
    for source in [
        "[[ a == b == c ]]\n",
        "[[ a < b < c ]]\n",
        "[[ 1 -eq 1 -eq 1 ]]\n",
        "[[ -n a = b ]]\n",
        "[[ -n $var && ]]\n",
        "[[ -n && - ]]\n",
        "[[ -n && -f ]]\n",
    ] {
        run_known_gap(source);
    }
}

#[test]
fn test_dash_operand_single_bracket_arguments_stay_a_command() {
    for source in [
        "[ a b ]\n",
        "[ \"$x\" -a \"$y\" ]\n",
        "[ \"$x\" -o \"$y\" ]\n",
        "[ -eq -gt ]\n",
        "[ a b c ]\n",
        "[ \"$x\" \"$y\" ]\n",
        "[ a \"b c\" ]\n",
        "[ \"(\" \"$a\" != x \")\" ]\n",
        "[ a b ] >out\n",
    ] {
        run_clean(source);
    }
    let analysis = run_clean("if [ a b ]; then echo hi; fi\n");
    assert_eq!(callees(&analysis), ["echo"]);
    run_known_gap("[[ foo bar ]]\n");
}

#[test]
fn negated_case_empty_brace_groups_are_rejected() {
    for source in ["! { }\n", "f() { }\n"] {
        run_known_gap(source);
    }
    let analysis = run_clean("! { printf grouped; }\n");
    assert_eq!(callees(&analysis), ["printf"]);
    run_clean("! { :; }\n");
}

#[test]
fn a_dash_a_declaration_records_its_field_copy() {
    let analysis = run_clean(
        "declare -A seed=([aa]=1 [bb]=2)\n\
         declare -A clone=([aa]=\"${seed[aa]}\" [bb]=${seed[bb]})\n",
    );
    assert_eq!(analysis.facts.field_copies.len(), 1);
    assert_eq!(analysis.facts.field_copies[0].source, Some("seed"));
    assert_eq!(analysis.facts.field_copies[0].fields, 2);

    for source in [
        "declare -A seed=([aa]=1 [bb]=2)\n\
         declare -a clone=([aa]=\"${seed[aa]}\" [bb]=${seed[bb]})\n",
        "declare -A seed=([aa]=1 [bb]=2)\n\
         declare -A clone=([aa]=\"${seed[aa]}\" [cc]=${seed[bb]})\n",
    ] {
        let analysis = run_clean(source);
        assert!(analysis.facts.field_copies.is_empty(), "{source}");
    }

    let analysis = run_clean("run -A -n target\n");
    assert_eq!(callees(&analysis), ["run"]);
    let args = &analysis.facts.calls[0].args;
    assert_eq!(args.len(), 3);
    assert_eq!(args[0].shape, ArgShape::Str { longest_static: 2 });
    assert_eq!(args[1].shape, ArgShape::Str { longest_static: 2 });
    assert_eq!(args[2].shape, ArgShape::Str { longest_static: 6 });
}
