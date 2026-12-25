mod binds;
mod custom;
mod cx;
mod emit;
mod generated;
mod header_comments;
mod hooks;
mod lang;
mod lean_recovery;
mod shadow;
mod shapes;
mod spec;
mod tainted;
mod walk;

use std::collections::HashMap;
use std::collections::HashSet;
use std::collections::hash_map::Entry;
use std::ops::ControlFlow;
use std::ops::Range;
use std::time::{Duration, Instant};

use sloplint_core::facts::implementation::Implementation;
use sloplint_core::facts::{FileFacts, WorldFacts};
use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_core::{CommentText, CustomHit, Pos};
use tree_sitter::{Node, ParseOptions, ParseState, Parser, Point, Tree};

use custom::CustomHits;
pub use custom::CustomRules;
pub use generated::is_generated;
pub use lang::shadowed_sources;
use spec::spec;
pub use tainted::TaintedLines;

pub struct Parsers<'o> {
    parsers: HashMap<Lang, Parser>,
    ocaml_interfaces: Option<&'o HashSet<String>>,
}

impl Default for Parsers<'_> {
    fn default() -> Self {
        Self::new()
    }
}

/// Shared wall-clock budget across initial, fallback, and rescue parses for one file.
const PARSE_BUDGET: Duration = Duration::from_secs(10);

impl<'o> Parsers<'o> {
    pub fn new() -> Self {
        Parsers {
            parsers: HashMap::new(),
            ocaml_interfaces: None,
        }
    }

    pub fn with_ocaml_interfaces(interfaces: &'o HashSet<String>) -> Self {
        Parsers {
            parsers: HashMap::new(),
            ocaml_interfaces: Some(interfaces),
        }
    }

    /// Parses `source`, abandoning the parse once `deadline` passes.
    fn parse(
        &mut self,
        lang: Lang,
        source: &str,
        deadline: Instant,
    ) -> Option<(Tree, Vec<Range<usize>>)> {
        if Instant::now() >= deadline {
            return None;
        }
        let parser = match self.parsers.entry(lang) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let language = spec(lang).language.clone();
                let mut parser = Parser::new();
                parser
                    .set_language(&language)
                    .unwrap_or_else(|error| panic!("grammar for {lang:?} failed to load: {error}"));
                entry.insert(parser)
            }
        };
        let result = parse_bytes(parser, source.as_bytes(), deadline);
        if lang == Lang::Lean
            && let Some(tree) = &result
            && tree.root_node().has_error()
            && let Some((rewritten, synthetic)) = lang::lean::normalize::rewrite(source)
            && let Some(retried) = parse_bytes(parser, rewritten.as_bytes(), deadline)
            && !retried.root_node().has_error()
            && !lang::lean::normalize::invalid_anonymous_term_let(retried.root_node(), source)
        {
            return Some((retried, synthetic));
        }
        result.map(|tree| (tree, Vec::new()))
    }
}

fn parse_bytes(parser: &mut Parser, bytes: &[u8], deadline: Instant) -> Option<Tree> {
    if Instant::now() >= deadline {
        return None;
    }
    let mut read = |offset: usize, _: Point| -> &[u8] {
        if offset < bytes.len() {
            &bytes[offset..]
        } else {
            &[]
        }
    };
    let mut cancel = |_: &ParseState| {
        if Instant::now() >= deadline {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    let options = ParseOptions::new().progress_callback(&mut cancel);
    let result = parser.parse_with_options(&mut read, None, Some(options));
    if result.is_none() {
        parser.reset();
    }
    result
}

pub struct FileInput<'s> {
    pub lang: Lang,
    /// The path relative to the project root, `/`-separated.
    pub path: &'s str,
    pub source: &'s str,
    pub role: CodeRole,
}

pub struct Analysis<'s> {
    pub facts: FileFacts<'s>,
    pub comments: Vec<CommentText<'s>>,
    pub parse_error: Option<Pos>,
    pub partial: bool,
    pub tainted: TaintedLines,
    pub timed_out: bool,
    pub custom_hits: Vec<CustomHit<'s>>,
    pub custom_capped: Vec<&'s str>,
}

fn timeout_analysis<'s>(input: &FileInput<'s>) -> Analysis<'s> {
    Analysis {
        facts: walk::empty_facts(input, input.lang),
        comments: Vec::new(),
        parse_error: Some(Pos { line: 1, byte: 0 }),
        partial: false,
        tainted: TaintedLines::default(),
        timed_out: true,
        custom_hits: Vec::new(),
        custom_capped: Vec::new(),
    }
}

pub fn analyze<'s>(
    parsers: &mut Parsers<'_>,
    input: &FileInput<'s>,
    custom: &'s CustomRules,
) -> Analysis<'s> {
    analyze_with_filter(parsers, input, custom, &|_| true)
}

pub fn analyze_with_filter<'s>(
    parsers: &mut Parsers<'_>,
    input: &FileInput<'s>,
    custom: &'s CustomRules,
    eligible: &dyn Fn(usize) -> bool,
) -> Analysis<'s> {
    analyze_file(parsers, input, custom, eligible).0
}

pub type SwiftScopes = Box<[(usize, Box<str>)]>;

pub struct ProjectAnalysis<'s> {
    pub analysis: Analysis<'s>,
    pub world: WorldFacts,
    pub swift_scopes: SwiftScopes,
    pub implementation: Option<Implementation>,
}

pub fn analyze_project_file<'s>(
    parsers: &mut Parsers<'_>,
    input: &FileInput<'s>,
    custom: &'s CustomRules,
) -> ProjectAnalysis<'s> {
    analyze_project_file_with_filter(parsers, input, custom, &|_| true)
}

pub fn analyze_project_file_with_filter<'s>(
    parsers: &mut Parsers<'_>,
    input: &FileInput<'s>,
    custom: &'s CustomRules,
    eligible: &dyn Fn(usize) -> bool,
) -> ProjectAnalysis<'s> {
    let (analysis, tree) = analyze_file(parsers, input, custom, eligible);
    let mut world = WorldFacts::from_facts(&analysis.facts);
    let facts = &analysis.facts;
    let mut swift_scopes = SwiftScopes::default();
    let implementation = tree.and_then(|tree| {
        let root = tree.root_node();
        match facts.lang {
            Lang::Swift => {
                swift_scopes = lang::swift::qualify_protocols(root, facts, &mut world);
                None
            }
            Lang::Dafny => {
                lang::dafny::traits::resolve(root, facts, &mut world);
                None
            }
            Lang::Logos => lang::logos::properties::collect(root, facts).map(Implementation::Logos),
            Lang::Go => lang::go::contracts::collect(root, facts).map(Implementation::Go),
            Lang::ObjC => lang::objc::classes::collect(root, facts).map(Implementation::Objc),
            _ => None,
        }
    });
    ProjectAnalysis {
        analysis,
        world,
        swift_scopes,
        implementation,
    }
}

fn analyze_file<'s>(
    parsers: &mut Parsers<'_>,
    input: &FileInput<'s>,
    custom: &'s CustomRules,
    eligible: &dyn Fn(usize) -> bool,
) -> (Analysis<'s>, Option<Tree>) {
    let deadline = Instant::now() + PARSE_BUDGET;
    let Some((tree, synthetic)) = parsers.parse(input.lang, input.source, deadline) else {
        return (timeout_analysis(input), None);
    };
    if tree.root_node().has_error() {
        return retry_analysis(parsers, input, &tree, custom, eligible, deadline);
    }
    if let Some(pos) = context_error(input.lang, input.source, &tree) {
        return (
            syntax_failure(parsers, input, (input.lang, &tree), pos),
            None,
        );
    }
    (
        clean_analysis(
            parsers, input, input.lang, &tree, &synthetic, custom, eligible,
        ),
        matches!(
            input.lang,
            Lang::Swift | Lang::Dafny | Lang::Logos | Lang::Go | Lang::ObjC
        )
        .then_some(tree),
    )
}

fn context_error(lang: Lang, source: &str, tree: &Tree) -> Option<Pos> {
    match lang {
        Lang::C => lang::c_family::flow::orphan_alternative(tree.root_node(), source),
        Lang::ObjC => lang::c_family::flow::orphan_alternative(tree.root_node(), source)
            .or_else(|| lang::objc::selectors::error(tree.root_node(), source)),
        Lang::Nim => lang::nim::invalid_token(tree.root_node(), source),
        Lang::TypeScript => {
            lang::typescript::invalid_alias(tree.root_node(), source, Lang::TypeScript)
        }
        Lang::Tsx => lang::typescript::invalid_alias(tree.root_node(), source, Lang::Tsx),
        _ => None,
    }
}

fn retry_analysis<'s>(
    parsers: &mut Parsers<'_>,
    input: &FileInput<'s>,
    tree: &Tree,
    custom: &'s CustomRules,
    eligible: &dyn Fn(usize) -> bool,
    deadline: Instant,
) -> (Analysis<'s>, Option<Tree>) {
    for &fallback in input.lang.parse_fallbacks(input.path) {
        let Some((retried, synthetic)) = parsers.parse(fallback, input.source, deadline) else {
            return (timeout_analysis(input), None);
        };
        if !retried.root_node().has_error() {
            if let Some(pos) = context_error(fallback, input.source, &retried) {
                return (
                    syntax_failure(parsers, input, (fallback, &retried), pos),
                    None,
                );
            }
            return (
                clean_analysis(
                    parsers, input, fallback, &retried, &synthetic, custom, eligible,
                ),
                (fallback == Lang::ObjC).then_some(retried),
            );
        }
    }
    let rescued = if input.lang == Lang::Lean {
        lean_recovery::rescue(parsers, input, tree, custom, eligible, deadline)
    } else {
        rescue_analysis(parsers, input, input.lang, tree, custom, eligible, deadline)
    };
    if let Some(rescued) = rescued {
        return (rescued, None);
    }
    let root = tree.root_node();
    let pos = first_error_pos(root).unwrap_or_else(|| root_end_pos(root));
    (
        syntax_failure(parsers, input, (input.lang, tree), pos),
        None,
    )
}

fn syntax_failure<'s>(
    parsers: &Parsers<'_>,
    input: &FileInput<'s>,
    parsed: (Lang, &Tree),
    pos: Pos,
) -> Analysis<'s> {
    let (lang, tree) = parsed;
    let hooks = lang::hooks_for(lang, input.path, parsers.ocaml_interfaces);
    let comments = spec(lang)
        .walk_comments(hooks, input, tree.root_node())
        .comments;
    Analysis {
        facts: walk::empty_facts(input, lang),
        comments,
        parse_error: Some(pos),
        partial: false,
        tainted: TaintedLines::default(),
        timed_out: false,
        custom_hits: Vec::new(),
        custom_capped: Vec::new(),
    }
}

const MAX_RESCUE_ROUNDS: usize = 3;

fn rescue_analysis<'s>(
    parsers: &mut Parsers<'_>,
    input: &FileInput<'s>,
    lang: Lang,
    first_tree: &Tree,
    custom: &'s CustomRules,
    eligible: &dyn Fn(usize) -> bool,
    deadline: Instant,
) -> Option<Analysis<'s>> {
    let first_pos = first_error_pos(first_tree.root_node())?;
    let mut text = input.source.as_bytes().to_vec();
    let mut tree = first_tree.clone();
    let mut tainted = Vec::new();
    for _ in 0..MAX_RESCUE_ROUNDS {
        let errors = error_regions(tree.root_node());
        if errors.is_empty() {
            return None;
        }
        for region in errors {
            tainted.push(region.lines);
            for byte in &mut text[region.bytes] {
                if *byte != b'\n' {
                    *byte = b' ';
                }
            }
        }
        let source = std::str::from_utf8(&text).ok()?;
        let Some((reparsed, synthetic)) = parsers.parse(lang, source, deadline) else {
            return Some(timeout_analysis(input));
        };
        tree = reparsed;
        if !tree.root_node().has_error() && context_error(lang, source, &tree).is_none() {
            if tree.root_node().named_child_count() == 0 {
                return None;
            }
            let mut analysis =
                clean_analysis(parsers, input, lang, &tree, &synthetic, custom, eligible);
            merge_comments(parsers, input, first_tree, &mut analysis);
            analysis.parse_error = Some(first_pos);
            analysis.partial = true;
            analysis.tainted = TaintedLines::new(tainted);
            return Some(analysis);
        }
    }
    None
}

struct ErrorRegion {
    bytes: Range<usize>,
    lines: (u32, u32),
}

fn error_regions(root: Node<'_>) -> Vec<ErrorRegion> {
    let mut errors = Vec::new();
    let mut stack = vec![(root, line_range(root))];
    while let Some((node, lines)) = stack.pop() {
        if node.is_error() {
            errors.push(ErrorRegion {
                bytes: node.byte_range(),
                lines,
            });
            continue;
        }
        if !node.has_error() {
            continue;
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if child.has_error() {
                let lines = if node == root {
                    line_range(child)
                } else {
                    lines
                };
                stack.push((child, lines));
            }
        }
    }
    errors
}

fn line_range(node: Node<'_>) -> (u32, u32) {
    (
        hooks::narrow(node.start_position().row) + 1,
        hooks::narrow(node.end_position().row) + 1,
    )
}

fn merge_comments<'s>(
    parsers: &Parsers<'_>,
    input: &FileInput<'s>,
    first_tree: &Tree,
    analysis: &mut Analysis<'s>,
) {
    let hooks = lang::hooks_for(input.lang, input.path, parsers.ocaml_interfaces);
    let original = spec(input.lang)
        .walk_comments(hooks, input, first_tree.root_node())
        .comments;
    let mut seen: HashSet<(u32, &str)> = analysis
        .comments
        .iter()
        .map(|comment| (comment.start_line, comment.text))
        .collect();
    for comment in original {
        if seen.insert((comment.start_line, comment.text)) {
            analysis.comments.push(comment);
        }
    }
    analysis.comments.sort_by_key(|comment| comment.start_line);
}

fn clean_analysis<'s>(
    parsers: &Parsers<'_>,
    input: &FileInput<'s>,
    parsed_as: Lang,
    tree: &Tree,
    synthetic: &[Range<usize>],
    custom: &'s CustomRules,
    eligible: &dyn Fn(usize) -> bool,
) -> Analysis<'s> {
    let hooks = lang::hooks_for(parsed_as, input.path, parsers.ocaml_interfaces);
    let walked = spec(parsed_as).walk(hooks, input, tree.root_node());
    let CustomHits { hits, capped } =
        custom.run_filtered(tree, input.source, parsed_as, synthetic, eligible);
    Analysis {
        facts: walked.facts,
        comments: walked.comments,
        parse_error: None,
        partial: false,
        tainted: TaintedLines::default(),
        timed_out: false,
        custom_hits: hits,
        custom_capped: capped,
    }
}

fn first_error_pos(root: Node<'_>) -> Option<Pos> {
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        if node.is_error() || node.is_missing() {
            return Some(hooks::pos_of(node));
        }
        if cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return None;
            }
        }
    }
}

fn root_end_pos(root: Node<'_>) -> Pos {
    Pos {
        line: hooks::narrow(root.end_position().row) + 1,
        byte: hooks::narrow(root.end_byte()),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;
    use std::time::Instant;

    use sloplint_core::Pos;
    use sloplint_core::lang::Lang;
    use sloplint_core::role::CodeRole;

    use super::{Analysis, CustomRules, FileInput, Parsers, retry_analysis, spec};

    static NO_CUSTOM: LazyLock<CustomRules> =
        LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

    fn retry_past_deadline<'s>(path: &'s str, source: &'s str) -> Analysis<'s> {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&spec(Lang::C).language)
            .expect("C language loads");
        let tree = parser.parse(source, None).expect("tree");
        assert!(
            tree.root_node().has_error(),
            "{path}: the first parse must fail to reach the retries"
        );
        let input = FileInput {
            lang: Lang::C,
            path,
            source,
            role: CodeRole::Library,
        };
        let (analysis, retained) = retry_analysis(
            &mut Parsers::new(),
            &input,
            &tree,
            &NO_CUSTOM,
            &|_| true,
            Instant::now(),
        );
        assert!(
            retained.is_none(),
            "{path}: timed-out trees cannot contribute package evidence"
        );
        analysis
    }

    fn assert_timed_out(analysis: &Analysis<'_>, path: &str) {
        assert!(
            analysis.timed_out,
            "{path}: a parse the deadline cut must report a timeout, not a syntax error at {:?}",
            analysis.parse_error
        );
        assert_eq!(
            analysis.parse_error,
            Some(Pos { line: 1, byte: 0 }),
            "{path}: the timeout anchors at the file start"
        );
        assert!(!analysis.partial, "{path}: nothing was salvaged");
        assert!(
            analysis.facts.functions.is_empty(),
            "{path}: a timeout yields no facts"
        );
    }

    #[test]
    fn a_fallback_parse_past_the_deadline_reports_a_timeout() {
        let source: String = (0..40)
            .map(|n| {
                format!(
                    "class Widget{n} {{\npublic:\n    int value() const {{ return value_; }}\nprivate:\n    int value_ = {n};\n}};\n"
                )
            })
            .collect();
        assert_timed_out(&retry_past_deadline("widget.h", &source), "widget.h");
    }

    #[test]
    fn a_rescue_parse_past_the_deadline_reports_a_timeout() {
        let mut source: String = (0..40)
            .map(|n| format!("int value{n}(void) {{ return {n}; }}\n"))
            .collect();
        source.push_str("int broken = @@;\n");
        assert_timed_out(&retry_past_deadline("broken.c", &source), "broken.c");
    }
}
