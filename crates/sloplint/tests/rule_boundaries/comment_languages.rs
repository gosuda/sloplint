use sloplint::{RunOptions, run};
use sloplint_core::config::{Mode, Strictness};
use sloplint_core::lang::{ALL_LANGS, Lang};
use sloplint_core::rules::RuleFilter;
use sloplint_core::suppress::RulePattern;

const NOISE: &str = "slop/comment-noise";
const STEP: &str = "slop/step-comment";

#[test]
fn every_language_reports_file_dividers_but_only_body_steps() {
    let tmp = tempfile::tempdir().unwrap();
    let mut expected = Vec::new();
    let mut languages = Vec::new();
    for &(path, marker, header, declaration, implementation) in SAMPLES {
        let lang = Lang::from_path(path).unwrap();
        languages.push(lang);
        let end = if marker == "(*" { " *)" } else { "" };
        let comment = |text: &str| format!("{marker} {text}{end}");
        let implementation = implementation
            .replace("@1", &comment("Step 1: Read input"))
            .replace("@2", &comment("Step 2: Apply"));
        let source = format!(
            "{header}\n{}\n\n{}\n\n{}\n{declaration}\n{}\n{implementation}\n",
            comment("================"),
            comment("The base must stay positive because zero denotes missing values."),
            comment("Step 1: Declare"),
            comment("Step 2: Implement"),
        );
        std::fs::write(tmp.path().join(path), &source).unwrap();
        let line = |needle: &str| {
            let index = source.lines().position(|s| s.contains(needle)).unwrap();
            u32::try_from(index + 1).unwrap()
        };
        expected.push((path, line("================"), NOISE));
        if lang != Lang::OcamlInterface {
            expected.push((path, line("Step 1: Read input"), STEP));
        }
    }
    languages.sort_unstable();
    assert_eq!(languages, ALL_LANGS);
    let patterns = [NOISE, STEP, "meta/parse-error"]
        .into_iter()
        .map(|id| RulePattern::parse(id).unwrap())
        .collect();
    let report = run(&RunOptions {
        cwd: tmp.path().to_path_buf(),
        root: Some(tmp.path().to_path_buf()),
        strictness: Some(Strictness::Strict),
        mode: Some(Mode::Threshold),
        rule_filter: RuleFilter(patterns),
        use_cache: false,
        fail_on_skipped: true,
        jobs: 1,
        ..RunOptions::default()
    })
    .unwrap();
    assert_eq!(
        usize::try_from(report.summary.files).unwrap(),
        ALL_LANGS.len()
    );
    assert_eq!(report.summary.skipped, 0);
    let mut actual: Vec<_> = report
        .findings
        .iter()
        .map(|f| (&*f.path, f.line, &*f.rule))
        .collect();
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}

const JS: &str = "function scale() {
  @1
  const x = base;
  @2
  return x + 1;
}";
const PYTHON: &str = "def scale():
    seed = BASE
    @1
    x = seed
    @2
    return x + 1";
const GO: &str = "func scale() int {
  @1
  x := base
  @2
  return x + 1
}";
const C: &str = "int scale(void) {
  @1
  int x = base;
  @2
  return x + 1;
}";

const SAMPLES: &[(&str, &str, &str, &str, &str)] = &[
    (
        "scale.rs",
        "//",
        "",
        "const BASE: i32 = 1;",
        "fn scale() -> i32 {
  let _: (
    // Step 1: Read
    u8,
    // Step 2: Apply
    u16,
  ) = (1, 2);
  @1
  let x = BASE;
  @2
  x + 1
}",
    ),
    (
        "scale.ts",
        "//",
        "",
        "const base = 1;",
        "class Scale<T> {
  scale() {
    let x:
      // Step 1: Read
      | string
      // Step 2: Apply
      | number;
    @1
    x = base;
    @2
    return x + 1;
  }
}",
    ),
    ("scale.tsx", "//", "", "const base = 1;", JS),
    ("scale.js", "//", "", "const base = 1;", JS),
    ("scale.py", "#", "", "BASE = 1", PYTHON),
    ("scale.bzl", "#", "", "BASE = 1", PYTHON),
    ("scale.go", "//", "package scale", "const base = 1", GO),
    ("scale.lgo", "//", "package scale", "const base = 1", GO),
    (
        "Scale.java",
        "//",
        "",
        "class Defaults { static final int BASE = 1; }",
        "class Scale {
  int scale() {
    @1
    int x = Defaults.BASE;
    @2
    return x + 1;
  }
}",
    ),
    (
        "Scale.kt",
        "//",
        "",
        "const val BASE = 1",
        "fun scale(): Int {
  @1
  val x = BASE
  @2
  return x + 1
}",
    ),
    (
        "Scale.cs",
        "//",
        "",
        "class Defaults { public const int Base = 1; }",
        "class Scale {
  int Apply() {
    @1
    int x = Defaults.Base;
    @2
    return x + 1;
  }
}",
    ),
    ("scale.c", "//", "", "static const int base = 1;", C),
    ("scale.cpp", "//", "", "static const int base = 1;", C),
    ("scale.m", "//", "", "static const int base = 1;", C),
    (
        "scale.php",
        "//",
        "<?php",
        "const BASE = 1;",
        "function scale() {
  @1
  $x = BASE;
  @2
  return $x + 1;
}",
    ),
    (
        "scale.rb",
        "#",
        "",
        "BASE = 1",
        "def scale
  seed = BASE
  @1
  x = seed
  @2
  x + 1
end",
    ),
    (
        "scale.sh",
        "#",
        "",
        "base=1",
        "scale() {
  @1
  local x=$base
  @2
  echo $((x + 1))
}",
    ),
    (
        "scale.ps1",
        "#",
        "",
        "$base = 1",
        "function Get-Scale {
  param()
  @1
  $x = $base
  @2
  $x + 1
}",
    ),
    (
        "scale.swift",
        "//",
        "",
        "let base = 1",
        "func scale() -> Int {
  let seed = base
  @1
  let x = seed
  @2
  return x + 1
}",
    ),
    (
        "scale.R",
        "#",
        "",
        "base <- 1",
        "scale <- function() {
  @1
  x <- base
  @2
  x + 1
}",
    ),
    (
        "Scale.scala",
        "//",
        "",
        "object Defaults { val base = 1 }",
        "object Scale {
  def apply(): Int = {
    @1
    val x = Defaults.base
    @2
    x + 1
  }
}",
    ),
    (
        "scale.dart",
        "//",
        "",
        "const base = 1;",
        "int scale() {
  @1
  final x = base;
  @2
  return x + 1;
}",
    ),
    (
        "scale.zig",
        "//",
        "",
        "const base: i32 = 1;",
        "fn scale() i32 {
  @1
  const x = base;
  @2
  return x + 1;
}",
    ),
    (
        "scale.ml",
        "(*",
        "",
        "let base = 1",
        "let scale n =
  let seed = base in
  @1
  let x = seed in
  @2
  x + n",
    ),
    (
        "scale.mli",
        "(*",
        "",
        "val base : int",
        "val scale :
  @1
  int ->
  @2
  int",
    ),
    (
        "scale.odin",
        "//",
        "package scale",
        "base :: 1",
        "scale :: proc() -> int {
  @1
  x := base
  @2
  return x + 1
}",
    ),
    (
        "Scale.lean",
        "--",
        "",
        "def base : Nat := 1",
        "def scale (n : Nat) : Nat :=
  let seed := base
  @1
  let x := seed
  @2
  x + n",
    ),
    (
        "Scale.qnt",
        "//",
        "module Scale {",
        "pure val base = 1",
        "pure def scale(n: int): int = {
  @1
  val x = base
  @2
  x + n
}
}",
    ),
    (
        "Scale.tla",
        "\\*",
        "---- MODULE Scale ----",
        "CONSTANT Base",
        "ScaleValue(n) ==
  /\\ n = n
  @1
  /\\ n = Base
  @2
  /\\ Base = n
====",
    ),
    (
        "scale.als",
        "//",
        "",
        "sig Node {}",
        "pred active[n: Node] {
  @1
  some n
  @2
  n in Node
}",
    ),
    (
        "Scale.dfy",
        "//",
        "",
        "const Base: int := 1",
        "method Scale() returns (result: int) {
  @1
  var x := Base;
  @2
  result := x + 1;
}",
    ),
    (
        "scale.rkt",
        ";",
        "#lang typed/racket",
        "(define base 1)
(define (run)
  (: inc (->
    ; Step 1: Input
    Integer
    ; Step 2: Output
    Integer))
  (define (inc n) (+ n 1))
  (quote-syntax (
    ; Step 1: First datum
    a
    ; Step 2: Second datum
    b))
  (inc 2))",
        "(define (scale n)
  @1
  (define seed base)
  (define x seed)
  @2
  (+ x n))",
    ),
    (
        "scale.nim",
        "#",
        "",
        "const base = 1",
        "proc scale(): int =
  let seed = base
  @1
  let x = seed
  @2
  return x + 1",
    ),
];
