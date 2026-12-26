use std::collections::BTreeMap;
use std::io::{self, BufWriter, Write};
use std::ops::Range;
use std::path::Path;
use std::process::ExitCode;

use annotate_snippets::renderer::DecorStyle;
use annotate_snippets::{AnnotationKind, Group, Level, Renderer, Snippet};
use clap::Parser;
use rayon::prelude::*;
use serde::Serialize;
use sloplint::cli::{BaselineArgs, CheckArgs, Cli, Command, Format, RulesArgs};
use sloplint::rules_cmd::{self, RulesRequest};
use sloplint::{
    Execution, Report, RunError, RunOptions, SourcePin, Summary, TerminalText, escape_path, init,
    next_control, update,
};
use sloplint_core::finding::line_starts;
use sloplint_core::{Confidence, Finding, RuleFilter, Severity};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(error) => return fail(&error.to_string(), 3),
    };
    match cli.command {
        None => check(&cwd, &cli.check),
        Some(Command::Check(args)) => check(&cwd, &args),
        Some(Command::Baseline(args)) => baseline(&cwd, &args),
        Some(Command::Rules(args)) => rules(&cwd, &args),
        Some(Command::Init) => match init::write_default(&cwd) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => report_error(&error),
        },
        Some(Command::Update) => self_update(),
    }
}

fn self_update() -> ExitCode {
    let Some(target) = update::TARGET else {
        return fail(
            "update: no release archive is published for this platform",
            3,
        );
    };
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => return fail(&format!("update: {error}"), 3),
    };
    let current = env!("CARGO_PKG_VERSION");
    let request = update::Request {
        repo: update::REPO,
        current,
        target,
        exe: &exe,
        verify: update::attested,
    };
    let text = match update::update(&request) {
        Ok(outcome) if outcome.updated => format!(
            "sloplint updated {current} -> {}: {}\n",
            outcome.latest,
            exe.display()
        ),
        Ok(outcome) => format!(
            "sloplint {current} is up to date (latest release {})\n",
            outcome.latest
        ),
        Err(error) => return fail(&format!("update: {error}"), 3),
    };
    ExitCode::from(print_text_status(&text, TextKind::Plain))
}

/// Exits in-scope so the run's heap stays reachable for LeakSanitizer; output is flushed first, so bytes match a return.
fn check(cwd: &Path, args: &CheckArgs) -> ExitCode {
    if args.json_version.is_some() && !matches!(args.format, Format::Json) {
        return fail("--json-version only applies to --format json", 2);
    }
    let json_version = args.json_version.unwrap_or(1);
    let root = args.run.select.root.as_deref();
    let config = args.run.select.config.as_deref();
    let paths = if args.paths.is_empty() {
        match sloplint::implicit_scope(cwd, root, config) {
            Ok(scope) => scope,
            Err(error) => return report_error(&error),
        }
    } else {
        args.paths.clone()
    };
    let options = RunOptions {
        cwd: cwd.to_path_buf(),
        root: args.run.select.root.clone(),
        config: args.run.select.config.clone(),
        paths,
        strictness: args.run.select.strictness.map(Into::into),
        mode: args.mode.map(Into::into),
        fail_on: args.fail_on.map(Into::into),
        min_confidence: args.min_confidence.map(Into::into),
        fail_on_skipped: args.fail_on_skipped,
        rule_filter: RuleFilter(args.rules.clone()),
        cache_root: sloplint::settings::cache_base(),
        use_cache: !args.run.no_cache,
        jobs: args.run.jobs.unwrap_or(0),
        write_baseline: false,
    };
    match sloplint::execute(&options) {
        Ok(execution) => {
            let success = if execution.decision.failed { 1 } else { 0 };
            let status = sink_status(emit(&execution, args.format, json_version), success);
            std::process::exit(i32::from(status));
        }
        Err(error) => report_error(&error),
    }
}

fn baseline(cwd: &Path, args: &BaselineArgs) -> ExitCode {
    let options = RunOptions {
        cwd: cwd.to_path_buf(),
        root: args.run.select.root.clone(),
        config: args.run.select.config.clone(),
        paths: Vec::new(),
        strictness: args.run.select.strictness.map(Into::into),
        mode: None,
        fail_on: None,
        min_confidence: None,
        fail_on_skipped: false,
        rule_filter: RuleFilter::default(),
        cache_root: sloplint::settings::cache_base(),
        use_cache: !args.run.no_cache,
        jobs: args.run.jobs.unwrap_or(0),
        write_baseline: true,
    };
    match sloplint::execute(&options) {
        Ok(execution) => {
            emit_warnings(&execution.report.warnings);
            let status: u8 = match execution.baseline_written.as_deref() {
                Some(path) => {
                    let text = format!(
                        "baseline: wrote {} entries to {}\n",
                        execution.report.summary.findings,
                        TerminalText::line(path)
                    );
                    print_text_status(&text, TextKind::Plain)
                }
                None => 0,
            };
            std::process::exit(i32::from(status));
        }
        Err(error) => report_error(&error),
    }
}

#[derive(Clone, Copy)]
enum TextKind {
    Plain,
    Json,
}

fn rules(cwd: &Path, args: &RulesArgs) -> ExitCode {
    let request = RulesRequest {
        cwd: cwd.to_path_buf(),
        root: args.select.root.clone(),
        config: args.select.config.clone(),
        strictness: args.select.strictness.map(Into::into),
        id: args.id.clone(),
        format: args.format,
    };
    let kind = if matches!(args.format, Format::Json) {
        TextKind::Json
    } else {
        TextKind::Plain
    };
    match rules_cmd::render(&request) {
        Ok(text) => ExitCode::from(print_text_status(&text, kind)),
        Err(error) => report_error(&error),
    }
}

const OUTPUT_BUFFER_BYTES: usize = 64 * 1024;
const RECORD_BUFFER_BYTES: usize = 1024;

fn with_buffered_stdout(write: impl FnOnce(&mut dyn Write) -> io::Result<()>) -> io::Result<()> {
    let raw = io::stdout();
    match anstream::AutoStream::choice(&raw) {
        anstream::ColorChoice::Never => {
            let mut buffer = BufWriter::with_capacity(OUTPUT_BUFFER_BYTES, raw.lock());
            let mut stripped = anstream::StripStream::new(&mut buffer as &mut dyn Write);
            write(&mut stripped)?;
            stripped.flush()
        }
        choice => {
            let mut out = BufWriter::with_capacity(
                OUTPUT_BUFFER_BYTES,
                anstream::AutoStream::new(raw, choice).lock(),
            );
            write(&mut out)?;
            out.flush()
        }
    }
}

fn emit_warnings(warnings: &[String]) {
    for warning in warnings {
        let _ = writeln!(io::stderr(), "sloplint: {}", TerminalText::line(warning));
    }
}

fn emit(execution: &Execution, format: Format, json_version: u32) -> io::Result<()> {
    emit_warnings(&execution.report.warnings);
    match format {
        Format::Agent => with_plain_stdout(|out| write_agent(execution, out)),
        Format::Human => with_buffered_stdout(|out| write_human(execution, out)),
        Format::Json => with_plain_stdout(|out| write_json(execution, out, json_version)),
    }
}

fn with_plain_stdout(write: impl FnOnce(&mut dyn Write) -> io::Result<()>) -> io::Result<()> {
    let mut out = BufWriter::with_capacity(OUTPUT_BUFFER_BYTES, io::stdout().lock());
    write(&mut out)?;
    out.flush()
}

fn write_agent(execution: &Execution, out: &mut dyn Write) -> io::Result<()> {
    const RENDER_CHUNK: usize = 2048;
    let report = &execution.report;
    let window = RENDER_CHUNK * execution.install(rayon::current_num_threads);
    for chunk in report.findings.chunks(window) {
        let buffers = execution.install(|| {
            chunk
                .par_chunks(RENDER_CHUNK)
                .map(render_findings)
                .collect::<io::Result<Vec<Vec<u8>>>>()
        })?;
        for buffer in &buffers {
            out.write_all(buffer)?;
        }
    }
    if !report.findings.is_empty() {
        writeln!(out)?;
        writeln!(out, "rules:")?;
        for (rule, why) in &report.rules_fired {
            writeln!(
                out,
                "  {}: {}",
                TerminalText::line(rule),
                TerminalText::line(why)
            )?;
        }
    }
    writeln!(out, "{}", summary_line(&report.summary))?;
    write_skipped_gate(&report.skipped_gate, out)
}

fn write_skipped_gate(
    gate: &[sloplint_core::baseline::SkippedEntry],
    out: &mut dyn Write,
) -> io::Result<()> {
    for entry in gate {
        writeln!(
            out,
            "skipped: {} ({})",
            TerminalText::line(&entry.path),
            TerminalText::line(&entry.reason),
        )?;
    }
    Ok(())
}

fn render_findings(findings: &[Finding]) -> io::Result<Vec<u8>> {
    let mut buffer = Vec::new();
    let mut digits = itoa::Buffer::new();
    for finding in findings {
        buffer.write_all(escape_path(&finding.path).as_bytes())?;
        buffer.write_all(b":")?;
        buffer.write_all(digits.format(finding.line).as_bytes())?;
        buffer.write_all(b":")?;
        buffer.write_all(digits.format(finding.column).as_bytes())?;
        buffer.write_all(b": ")?;
        buffer.write_all(finding.severity.as_str().as_bytes())?;
        buffer.write_all(b"/")?;
        buffer.write_all(finding.confidence.as_str().as_bytes())?;
        buffer.write_all(b": ")?;
        TerminalText::line(&finding.message).write_escaped(&mut buffer)?;
        buffer.write_all(b" [")?;
        TerminalText::line(&finding.rule).write_escaped(&mut buffer)?;
        buffer.write_all(b"]\n  context: ")?;
        TerminalText::line(&finding.context).write_escaped(&mut buffer)?;
        buffer.write_all(b"\n  fix: ")?;
        TerminalText::line(&finding.fix).write_escaped(&mut buffer)?;
        buffer.write_all(b"\n")?;
    }
    Ok(buffer)
}

#[derive(Serialize)]
struct JsonFinding<'a> {
    rule: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    owner: Option<&'a str>,
    severity: Severity,
    confidence: Confidence,
    path: &'a str,
    line: u32,
    column: u32,
    message: &'a str,
    fix: &'a str,
    context: &'a str,
    fingerprint: &'a str,
}

impl<'a> From<&'a Finding> for JsonFinding<'a> {
    fn from(finding: &'a Finding) -> Self {
        Self {
            rule: &finding.rule,
            owner: finding.owner.as_deref(),
            severity: finding.severity,
            confidence: finding.confidence,
            path: &finding.path,
            line: finding.line,
            column: finding.column,
            message: &finding.message,
            fix: &finding.fix,
            context: &finding.context,
            fingerprint: &finding.fingerprint,
        }
    }
}

fn write_json(execution: &Execution, out: &mut dyn Write, version: u32) -> io::Result<()> {
    let report = &execution.report;
    let mut record = Vec::with_capacity(RECORD_BUFFER_BYTES);
    write!(out, "{{\"version\":{version},\n \"findings\":[")?;
    for (index, finding) in report.findings.iter().enumerate() {
        if index > 0 {
            out.write_all(b",")?;
        }
        let wire = JsonFinding::from(finding);
        write_record(out, &mut record, &wire)?;
    }
    out.write_all(b"],\n \"rules\":")?;
    write_record(out, &mut record, &report.rules_fired)?;
    out.write_all(b",\n \"summary\":")?;
    write_record(out, &mut record, &report.summary)?;
    if !report.skipped_gate.is_empty() {
        out.write_all(b",\n \"skipped_gate\":")?;
        write_record(out, &mut record, &report.skipped_gate)?;
    }
    if version >= 2 {
        out.write_all(b",\n \"decision\":")?;
        write_record(out, &mut record, &execution.decision)?;
    }
    out.write_all(b"}\n")
}

fn write_record<T>(out: &mut dyn Write, record: &mut Vec<u8>, value: &T) -> io::Result<()>
where
    T: sonic_rs::Serialize + ?Sized,
{
    record.clear();
    sonic_rs::to_writer(&mut *record, value).map_err(io::Error::other)?;
    write_guarded(out, record)
}

fn write_guarded(out: &mut dyn Write, json: &[u8]) -> io::Result<()> {
    let mut run = 0;
    let mut at = 0;
    while let Some((off, width, code)) = next_control(json, at) {
        if code != 0x0a {
            out.write_all(&json[run..off])?;
            write!(out, "\\u{code:04x}")?;
            run = off + width;
        }
        at = off + width;
    }
    out.write_all(&json[run..])
}

fn write_human(execution: &Execution, out: &mut dyn Write) -> io::Result<()> {
    let renderer = Renderer::styled().decor_style(DecorStyle::Unicode);
    let mut sources = Sources {
        root: execution.root.as_path(),
        max_bytes: execution.max_file_bytes,
        pins: &execution.sources,
        current: None,
    };
    for finding in &execution.report.findings {
        let rendered = render_finding(&renderer, &mut sources, &execution.report, finding);
        writeln!(out, "{}", rendered.trim_end())?;
        writeln!(out)?;
    }
    writeln!(out, "{}", summary_line(&execution.report.summary))?;
    write_skipped_gate(&execution.report.skipped_gate, out)
}

struct Source {
    text: String,
    starts: Vec<u32>,
}

impl Source {
    fn new(text: String) -> Self {
        let starts = line_starts(&text);
        Source { text, starts }
    }

    fn line(&self, line: u32) -> Option<&str> {
        let index = usize::try_from(line.saturating_sub(1)).ok()?;
        let start = usize::try_from(*self.starts.get(index)?).ok()?;
        let rest = self.text.get(start..)?;
        let row = rest.split('\n').next()?;
        Some(row.strip_suffix('\r').unwrap_or(row))
    }
}

struct Sources<'a> {
    root: &'a Path,
    max_bytes: u64,
    pins: &'a BTreeMap<String, SourcePin>,
    current: Option<(String, Option<Source>)>,
}

enum SourceLine<'a> {
    Verified(&'a str),
    Unavailable,
}

impl Sources<'_> {
    fn line(&mut self, path: &str, line: u32) -> SourceLine<'_> {
        let cached = matches!(&self.current, Some((name, _)) if name == path);
        if !cached {
            let verified = self.pins.get(path).and_then(|pin| {
                sloplint::verify_source(&self.root.join(path), self.max_bytes, pin)
                    .and_then(|(text, matched)| matched.then_some(text))
            });
            self.current = Some((path.to_string(), verified.map(Source::new)));
        }
        match self
            .current
            .as_ref()
            .and_then(|(_, source)| source.as_ref())
        {
            Some(source) => source
                .line(line)
                .map_or(SourceLine::Unavailable, SourceLine::Verified),
            None => SourceLine::Unavailable,
        }
    }
}

fn render_finding(
    renderer: &Renderer,
    sources: &mut Sources<'_>,
    report: &Report,
    finding: &Finding,
) -> String {
    let (raw, annotate) = match sources.line(&finding.path, finding.line) {
        SourceLine::Verified(raw) => (raw.trim_end(), true),
        SourceLine::Unavailable => (finding.context.trim().lines().next().unwrap_or(""), false),
    };
    let text = TerminalText::line(raw).into_text();
    let text_len = text.len();
    let level = match finding.severity {
        sloplint_core::finding::Severity::Blocker => Level::ERROR,
        sloplint_core::finding::Severity::Critical => Level::WARNING,
        sloplint_core::finding::Severity::Major => Level::INFO,
        sloplint_core::finding::Severity::Minor => Level::NOTE,
        sloplint_core::finding::Severity::Info => Level::HELP,
    };
    let why = report
        .rules_fired
        .get(&*finding.rule)
        .map_or("", String::as_str);
    let head = format!(
        "{}/{}: {}",
        finding.severity.as_str(),
        finding.confidence.as_str(),
        finding.message
    );
    let title = level
        .primary_title(TerminalText::line(&head).into_text())
        .id(TerminalText::line(&finding.rule).into_text());
    let snippet = Snippet::source(text)
        .line_start(usize::try_from(finding.line).unwrap_or(usize::MAX))
        .path(TerminalText::line(&finding.path).into_text())
        .fold(false);
    let snippet = if annotate {
        let start = span_for(raw, finding.column).start;
        let span = TerminalText::line(&raw[..start]).into_text().len()..text_len;
        snippet.annotation(AnnotationKind::Primary.span(span))
    } else {
        snippet
    };
    let unavailable = (!annotate).then(|| {
        let location = format!("{}:{}:{}", finding.path, finding.line, finding.column);
        format!(
            "source unavailable at {location}: the file changed or could not be read after analysis"
        )
    });
    let mut groups = vec![Group::with_title(title).element(snippet)];
    if let Some(note) = &unavailable {
        groups.push(Group::with_title(
            Level::NOTE.secondary_title(TerminalText::line(note).into_text()),
        ));
    }
    groups.push(Group::with_title(
        Level::HELP.secondary_title(TerminalText::line(&finding.fix).into_text()),
    ));
    groups.push(Group::with_title(
        Level::NOTE.secondary_title(TerminalText::line(why).into_text()),
    ));
    renderer.render(&groups)
}

fn span_for(text: &str, column: u32) -> Range<usize> {
    let wanted = usize::try_from(column.saturating_sub(1)).unwrap_or(usize::MAX);
    let start = text
        .char_indices()
        .nth(wanted)
        .map_or(text.len(), |(index, _)| index);
    if start < text.len() {
        return start..text.len();
    }
    let last = text.char_indices().last().map_or(0, |(index, _)| index);
    last..text.len()
}

fn summary_line(summary: &Summary) -> String {
    format!(
        "summary: strictness={} files={} findings={} blocker={} critical={} major={} minor={} info={} baselined={} stale={} skipped={}",
        summary.strictness.as_str(),
        summary.files,
        summary.findings,
        summary.blocker,
        summary.critical,
        summary.major,
        summary.minor,
        summary.info,
        summary.baselined,
        summary.stale,
        summary.skipped
    )
}

fn print_text_status(text: &str, kind: TextKind) -> u8 {
    let written = with_buffered_stdout(|out| match kind {
        TextKind::Plain => write!(out, "{}", TerminalText::block(text)),
        TextKind::Json => write_guarded(out, text.as_bytes()),
    });
    sink_status(written, 0)
}

fn sink_status(result: io::Result<()>, success: u8) -> u8 {
    match result {
        Ok(()) => success,
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => success,
        Err(error) => {
            emit_error(&error.to_string());
            3
        }
    }
}

fn fail(message: &str, code: u8) -> ExitCode {
    emit_error(message);
    ExitCode::from(code)
}

fn emit_error(message: &str) {
    let _ = writeln!(
        io::stderr(),
        "sloplint: error: {}",
        TerminalText::line(message)
    );
}

fn report_error(error: &RunError) -> ExitCode {
    fail(&error.to_string(), error.exit_code())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sloplint::{RunOptions, execute};

    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(tmp.path().join("sloplint.toml"), "").expect("write sloplint.toml");
        for (rel, body) in files {
            std::fs::write(tmp.path().join(rel), body).expect("write source");
        }
        tmp
    }

    fn analyze(tmp: &Path) -> Execution {
        execute(&RunOptions {
            cwd: tmp.to_path_buf(),
            rule_filter: sloplint_core::rules::RuleFilter(vec![
                sloplint_core::RulePattern::parse("grep/generic-name").expect("rule pattern"),
            ]),
            use_cache: false,
            ..RunOptions::default()
        })
        .expect("execute")
    }

    fn human(execution: &Execution) -> String {
        let mut out = Vec::new();
        write_human(execution, &mut out).expect("write_human");
        let text = String::from_utf8(out).expect("utf8");
        strip_ansi(&text)
    }

    fn strip_ansi(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\u{1b}' {
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    #[test]
    fn renamed_source_after_analysis_does_not_relabel_the_snippet() {
        let tmp = project(&[("a.rs", "    pub fn handle() {}\n")]);
        let execution = analyze(tmp.path());
        std::fs::write(tmp.path().join("a.rs"), "    pub fn settle() {}\n").expect("rewrite");
        let out = human(&execution);
        assert!(out.contains("handle"), "finding text missing:\n{out}");
        assert!(
            !out.contains("settle()"),
            "the renamed source must not be drawn:\n{out}"
        );
        assert!(
            out.contains("source unavailable"),
            "the suppressed snippet must say why:\n{out}"
        );
        assert!(
            out.contains("pub fn handle() {}"),
            "the analyzed line must remain as the clipped preview:\n{out}"
        );
    }

    #[test]
    fn deleted_source_after_analysis_keeps_path_line_and_column() {
        let tmp = project(&[("a.rs", "pub fn handle() {}\npub fn process() {}\n")]);
        let execution = analyze(tmp.path());
        std::fs::remove_file(tmp.path().join("a.rs")).expect("delete");
        let out = human(&execution);
        assert!(out.contains("a.rs"), "path missing:\n{out}");
        assert!(
            out.contains("source unavailable at a.rs:2:8"),
            "the note must keep the original path, line, and column:\n{out}"
        );
        assert!(
            out.contains("1 │ pub fn handle() {}"),
            "the deleted file's analyzed line stays as the labeled preview:\n{out}"
        );
    }

    #[test]
    fn edit_after_analysis_suppresses_the_stale_snippet() {
        let tmp = project(&[("a.rs", "pub fn handle() {}\n")]);
        let execution = analyze(tmp.path());
        std::fs::write(
            tmp.path().join("a.rs"),
            "// unrelated edit elsewhere in the file\npub fn handle() {}\n",
        )
        .expect("rewrite");
        let out = human(&execution);
        assert!(
            out.contains("source unavailable"),
            "an edited file must not draw the analyzed line:\n{out}"
        );
        assert!(
            !out.contains("// unrelated edit"),
            "the new content must not leak into the snippet:\n{out}"
        );
    }

    #[test]
    fn unchanged_indented_unicode_source_keeps_its_snippet() {
        let tmp = project(&[(
            "a.rs",
            "    pub fn handle() { let _s = \"héllo — wörld\"; }\n",
        )]);
        let execution = analyze(tmp.path());
        let out = human(&execution);
        assert!(
            out.contains("héllo — wörld"),
            "the verified line must still render:\n{out}"
        );
        assert!(
            !out.contains("source unavailable"),
            "an unchanged file must not be marked unavailable:\n{out}"
        );
        let rows: Vec<&str> = out.lines().collect();
        let source_row = rows
            .iter()
            .position(|row| row.contains("pub fn handle()"))
            .expect("source row");
        let marker_row = rows[source_row + 1];
        let source_text = rows[source_row].split("│").nth(1).expect("source cell");
        let marker_text = marker_row.split("│").nth(1).expect("marker cell");
        let column = source_text.find("handle").expect("name column");
        assert_eq!(
            marker_text.find('━').expect("underline"),
            column,
            "the underline must sit under `handle` on the unchanged line:\n{out}"
        );
    }
}
