//! Keep the published custom-query contract for legacy separator tokens and PowerShell comment spans.

use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_core::{Confidence, CustomRuleSpec, Severity};
use sloplint_syntax::{CustomRules, FileInput, Parsers, analyze};

#[test]
fn legacy_separator_queries_keep_original_capture_spans() {
    for separator in [' ', '\t', '\u{a0}'] {
        let spec = CustomRuleSpec {
            id: "custom/separator".to_owned(),
            language: "powershell".to_owned(),
            grammar: None,
            severity: Severity::Info,
            confidence: Confidence::High,
            message: "Separator {match}".to_owned(),
            why: "Keep the existing anonymous token query contract.".to_owned(),
            fix: "Inspect the captured separator.".to_owned(),
            query: format!("\"{separator}\" @match"),
            include: Vec::new(),
            exclude: Vec::new(),
        };
        let rules = CustomRules::compile(&[spec]).expect("legacy separator query compiles");
        // These whole-gap spans were frozen on the pre-change grammar.
        // Both mixed controls were captured under its anonymous space token.
        for (gap, token) in [
            (" ", ' '),
            ("\t", '\t'),
            ("\u{a0}", '\u{a0}'),
            ("  ", ' '),
            ("\t\t", '\t'),
            ("\u{a0}\u{a0}", '\u{a0}'),
            (" \t\u{a0} ", ' '),
            ("\u{a0}\t ", ' '),
        ] {
            let source = format!("Capture-Native{gap}hello{gap}world\n");
            let input = FileInput {
                lang: Lang::PowerShell,
                path: "legacy.ps1",
                source: &source,
                role: CodeRole::Library,
            };
            let analysis = analyze(&mut Parsers::new(), &input, &rules);
            assert!(analysis.parse_error.is_none(), "{source:?}");
            assert!(!analysis.timed_out && analysis.custom_capped.is_empty());
            let actual: Vec<_> = analysis
                .custom_hits
                .iter()
                .map(|hit| {
                    let captured = hit
                        .captures
                        .iter()
                        .find(|(name, _)| *name == "match")
                        .expect("query returns its match capture")
                        .1;
                    (hit.pos.byte, captured)
                })
                .collect();
            let expected = if separator == token {
                vec![
                    (14, gap),
                    (
                        u32::try_from(19 + gap.len()).expect("small fixture offset"),
                        gap,
                    ),
                ]
            } else {
                Vec::new()
            };
            assert_eq!(
                actual,
                expected,
                "{source:?}, U+{:04X}",
                u32::from(separator)
            );
            println!(
                "LEGACY_SEPARATOR_QUERY U+{:04X} {:?} {:?}",
                u32::from(separator),
                gap,
                actual
            );
        }
    }
}

fn query_captures(source: &str, query: &str) -> Vec<(u32, String)> {
    let spec = CustomRuleSpec {
        id: "custom/here-string-comments".to_owned(),
        language: "powershell".to_owned(),
        grammar: None,
        severity: Severity::Info,
        confidence: Confidence::High,
        message: "Captured {match}".to_owned(),
        why: "Keep genuine PowerShell comment spans.".to_owned(),
        fix: "Inspect the captured text.".to_owned(),
        query: query.to_owned(),
        include: Vec::new(),
        exclude: Vec::new(),
    };
    let rules = CustomRules::compile(&[spec]).expect("here-string comment query compiles");
    let input = FileInput {
        lang: Lang::PowerShell,
        path: "here.ps1",
        source,
        role: CodeRole::Library,
    };
    let analysis = analyze(&mut Parsers::new(), &input, &rules);
    assert!(analysis.parse_error.is_none(), "{source:?}");
    assert!(!analysis.partial, "{source:?}");
    assert!(!analysis.timed_out && analysis.custom_capped.is_empty());
    analysis
        .custom_hits
        .iter()
        .map(|hit| {
            let captured = hit
                .captures
                .iter()
                .find(|(name, _)| *name == "match")
                .expect("query returns its match capture")
                .1;
            (hit.pos.byte, captured.to_owned())
        })
        .collect()
}

#[test]
fn expandable_here_string_comment_query_captures_only_genuine_comments() {
    for ending in ["\n", "\r\n"] {
        let subexpression = "$(Write-Output <# genuine subexpression #> value)";
        let lines = [
            "# genuine before hash",
            "<# genuine before block #>",
            "$quoted = @\"",
            "# sloplint-allow-file(grep/generic-name): quoted protocol text",
            "# sloplint-allow(nope/rule): quoted protocol text",
            "<# quoted block is text #>",
            "",
            "    # indented text",
            "$name# after interpolation",
            "\"$afterQuote",
            "interpolated $name $(Write-Output <# genuine subexpression #> value)",
            "\"@",
            "# genuine after hash",
            "<# genuine after block #>",
            "Write-Output $quoted",
        ];
        let mut source = lines.join(ending);
        source.push_str(ending);
        let at = |text: &str| {
            u32::try_from(source.find(text).expect("fixture text is present"))
                .expect("small fixture offset")
        };
        let actual = query_captures(&source, "(comment) @match");
        let expected: Vec<(u32, String)> = [
            "# genuine before hash",
            "<# genuine before block #>",
            "<# genuine subexpression #>",
            "# genuine after hash",
            "<# genuine after block #>",
        ]
        .into_iter()
        .map(|text| (at(text), text.to_owned()))
        .collect();
        assert_eq!(actual, expected, "{source:?}");
        assert_eq!(
            query_captures(
                &source,
                "(expandable_here_string_literal (variable) @match)"
            ),
            vec![
                (at("$name#"), "$name".to_owned()),
                (at("$afterQuote"), "$afterQuote".to_owned()),
                (at("$name $"), "$name".to_owned())
            ],
            "{source:?}"
        );
        assert_eq!(
            query_captures(
                &source,
                "(expandable_here_string_literal (sub_expression) @match)"
            ),
            vec![(at(subexpression), subexpression.to_owned())],
            "{source:?}"
        );
        let rules = CustomRules::compile(&[]).expect("empty rules compile");
        let input = FileInput {
            lang: Lang::PowerShell,
            path: "here.ps1",
            source: &source,
            role: CodeRole::Library,
        };
        let analysis = analyze(&mut Parsers::new(), &input, &rules);
        assert!(analysis.parse_error.is_none(), "{source:?}");
        let call = analysis
            .facts
            .calls
            .iter()
            .find(|call| call.pos.byte == at("Write-Output $quoted"))
            .expect("Write-Output call is present");
        assert_eq!(call.args.len(), 1, "{source:?}");
    }
}

#[test]
fn closed_block_comment_preserves_following_source_across_tick_and_hash_runs() {
    for ending in ["\n", "\r\n"] {
        for ticks in ["", "`", "``", "```"] {
            for hashes in ["", "#", "##"] {
                // Native invariant: a block comment ends at the first `#>`
                // and preceding backticks/`#` are comment text.
                let first = format!("<# note {ticks}{hashes}#>");
                let function_text = "function handle($p){ $p }";
                let second = "<# more #>";
                let source = format!("{first}{ending}{function_text}{ending}{second}{ending}");
                let byte = |n: usize| u32::try_from(n).expect("small fixture offset");
                let second_at = first.len() + ending.len() + function_text.len() + ending.len();
                assert_eq!(
                    query_captures(&source, "(comment) @match"),
                    vec![(0, first.clone()), (byte(second_at), second.to_owned())],
                    "{source:?}"
                );
                let analysis = super::powershell::run_clean(&source);
                let handle = analysis
                    .facts
                    .functions
                    .iter()
                    .find(|function| function.name == "handle")
                    .expect("handle function is present");
                assert_eq!(
                    handle.pos.byte,
                    byte(first.len() + ending.len() + "function ".len()),
                    "{source:?}"
                );
            }
        }
    }
}
