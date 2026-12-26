//! Custom rule files: explicit selection loads hidden and ignored files.

#[cfg(unix)]
use sloplint::{RunError, run};
#[cfg(unix)]
use sloplint_core::ConfigError;

use super::{custom_rule, run_ok, standard, tempdir, write};
#[cfg(unix)]
use super::{mkdir, symlink};

#[test]
fn audit_custom_files_hidden_and_ignored_are_loaded() {
    let (_tmp, root) = tempdir();
    write(&root, "src/main.rs", "fn main() { foo(); }\nfn foo() {}\n");
    write(
        &root,
        ".hidden.rs",
        "pub fn handle() { foo(); }\nfn foo() {}\n",
    );
    write(
        &root,
        "ignored.rs",
        "pub fn handle() { foo(); }\nfn foo() {}\n",
    );
    write(
        &root,
        "ignored-dir/src.rs",
        "pub fn handle() { foo(); }\nfn foo() {}\n",
    );
    write(
        &root,
        ".gitignore",
        "ignored-rules.toml\nignored.rs\nignored-dir/\n",
    );
    write(
        &root,
        ".hidden-rules.toml",
        &custom_rule("custom/hidden-hit"),
    );
    write(
        &root,
        "ignored-rules.toml",
        &custom_rule("custom/ignored-hit"),
    );
    write(&root, ".rules/a.toml", &custom_rule("custom/glob-hit"));
    write(
        &root,
        ".rules/nested/deep.toml",
        &custom_rule("custom/deep-hit"),
    );
    write(
        &root,
        "ignored-dir/b.toml",
        &custom_rule("custom/ignored-dir-hit"),
    );
    write(
        &root,
        "sloplint.toml",
        "[project]\ncustom_rule_files = [\".hidden-rules.toml\", \"ignored-rules.toml\", \".rules/*.toml\", \".rules/a.toml\", \"ignored-dir/*.toml\", \"empty-dir/*.toml\"]\n",
    );
    let report = run_ok(&standard(&root));
    for id in [
        "custom/hidden-hit",
        "custom/ignored-hit",
        "custom/glob-hit",
        "custom/deep-hit",
        "custom/ignored-dir-hit",
    ] {
        assert!(
            report
                .findings
                .iter()
                .any(|f| &*f.rule == id && &*f.path == "src/main.rs"),
            "explicit selection {id} produced no finding"
        );
    }
    assert!(
        report.findings.iter().all(|f| {
            &*f.path != ".hidden.rs" && &*f.path != "ignored.rs" && &*f.path != "ignored-dir/src.rs"
        }),
        "hidden or ignored sources must stay unlinted"
    );
}

#[test]
fn audit_custom_files_empty_match_is_allowed() {
    let (_tmp, root) = tempdir();
    write(&root, "src/main.rs", "fn main() { foo(); }\nfn foo() {}\n");
    write(
        &root,
        "src/lib.rs",
        "pub fn handle() { foo(); }\nfn foo() {}\n",
    );
    write(
        &root,
        "sloplint.toml",
        "[project]\ncustom_rule_files = [\"empty-dir/*.toml\"]\n",
    );
    let report = run_ok(&standard(&root));
    assert!(
        report
            .findings
            .iter()
            .all(|f| !f.rule.starts_with("custom/")),
        "empty selection must yield no custom findings"
    );
    assert!(
        report
            .findings
            .iter()
            .any(|f| &*f.rule == "grep/generic-name" && &*f.path == "src/lib.rs"),
        "run must still report ordinary findings alongside the empty selection"
    );
}

#[cfg(unix)]
#[test]
fn audit_custom_files_dir_symlink_is_not_followed() {
    let (_tmp, base) = tempdir();
    write(&base, "outside/evil.toml", &custom_rule("custom/evil-hit"));
    let root = base.join("proj");
    mkdir(&root.join("src"));
    write(&root, "src/main.rs", "fn main() { foo(); }\nfn foo() {}\n");
    write(&root, "ok.toml", &custom_rule("custom/ok-hit"));
    symlink(base.join("outside"), root.join("link"));
    symlink(root.join("ok.toml"), root.join("alias.toml"));
    write(
        &root,
        "sloplint.toml",
        "[project]\ncustom_rule_files = [\"ok.toml\", \"alias.toml\", \"link/*.toml\", \"link/evil.toml\"]\n",
    );
    let Err(error) = run(&standard(&root)) else {
        panic!("symlinked custom rule file must fail closed");
    };
    assert_eq!(error.exit_code(), 2);
    let RunError::Config(ConfigError::Glob { key, glob, .. }) = error else {
        panic!("expected ConfigError::Glob, got: {error:?}");
    };
    assert_eq!(key, "project.custom_rule_files");
    assert!(glob.contains("alias.toml"), "error must name alias.toml");
}

#[test]
fn audit_custom_files_leading_wildcard_skips_git() {
    let (_tmp, root) = tempdir();
    write(&root, "src/main.rs", "fn main() { foo(); }\nfn foo() {}\n");
    write(&root, "ok.sloplint.toml", &custom_rule("custom/ok-hit"));
    write(
        &root,
        "sub/nested.sloplint.toml",
        &custom_rule("custom/ok-nested-hit"),
    );
    write(
        &root,
        ".git/evil.sloplint.toml",
        &custom_rule("custom/evil-hit"),
    );
    write(
        &root,
        "sloplint.toml",
        "[project]\ncustom_rule_files = [\"**/*.sloplint.toml\"]\n",
    );
    let report = run_ok(&standard(&root));
    assert!(
        report
            .findings
            .iter()
            .any(|f| &*f.rule == "custom/ok-nested-hit" && &*f.path == "src/main.rs"),
        "leading wildcard must load nested rules while skipping .git"
    );
    assert!(
        report
            .findings
            .iter()
            .all(|f| &*f.rule != "custom/evil-hit"),
        ".git rule files must stay unloaded"
    );
}

#[cfg(unix)]
#[test]
fn audit_custom_files_project_root_symlink_is_followed() {
    let (_tmp, base) = tempdir();
    let real = base.join("real");
    mkdir(&real.join("src"));
    write(&real, "src/main.rs", "fn main() { foo(); }\nfn foo() {}\n");
    write(&real, "ok.toml", &custom_rule("custom/ok-hit"));
    write(
        &real,
        "sloplint.toml",
        "[project]\ncustom_rule_files = [\"ok.toml\"]\n",
    );
    let linked = base.join("linked");
    symlink(&real, &linked);
    let report = run_ok(&standard(&linked));
    assert!(
        report
            .findings
            .iter()
            .any(|f| &*f.rule == "custom/ok-hit" && &*f.path == "src/main.rs"),
        "project root symlink must still load its selections"
    );
}

#[test]
fn audit_custom_files_an_empty_array_in_the_main_file_still_loads_external_queries() {
    for header in ["", "custom_rules = []\n", "custom_rules = [{ id = \"custom/placeholder\", language = \"rust\", severity = \"minor\", message = \"m\", why = \"w\", fix = \"f\", query = \"(call_expression) @match\" }]\n"] {
        let (_tmp, root) = tempdir();
        write(&root, "src/main.rs", "fn main() { foo(); }\nfn foo() {}\n");
        write(&root, "extra.toml", &custom_rule("custom/from-file"));
        write(
            &root,
            "sloplint.toml",
            &format!("{header}[project]\ncustom_rule_files = [\"extra.toml\"]\n"),
        );
        let report = run_ok(&standard(&root));
        assert!(
            report
                .findings
                .iter()
                .any(|f| &*f.rule == "custom/from-file"),
            "external query must load beside `{header}`"
        );
        if header.is_empty() {
            assert!(
                !report
                    .findings
                    .iter()
                    .any(|f| &*f.rule == "custom/placeholder"),
                "the placeholder main rule must not fire on calls it does not name"
            );
        }
    }
}

#[test]
fn audit_custom_files_a_level_override_may_name_an_external_rule() {
    let (_tmp, root) = tempdir();
    write(&root, "src/main.rs", "fn main() { foo(); }\nfn foo() {}\n");
    write(&root, "extra.toml", &custom_rule("custom/from-file"));
    write(
        &root,
        "sloplint.toml",
        "[project]\ncustom_rule_files = [\"extra.toml\"]\n\n[rules.\"custom/from-file\"]\nlevel = \"off\"\n",
    );
    let report = run_ok(&standard(&root));
    assert!(
        !report
            .findings
            .iter()
            .any(|f| &*f.rule == "custom/from-file"),
        "an override naming an external rule must switch it off"
    );
}

#[cfg(unix)]
#[test]
fn audit_custom_files_a_duplicate_id_in_an_explicit_config_names_that_config() {
    let (_tmp, root) = tempdir();
    write(&root, "src/main.rs", "fn main() { foo(); }\nfn foo() {}\n");
    write(&root, "extra.toml", &custom_rule("custom/twice"));
    write(
        &root,
        "team.toml",
        &format!(
            "[project]\ncustom_rule_files = [\"extra.toml\"]\n\n{}",
            custom_rule("custom/twice")
        ),
    );
    let options = sloplint::RunOptions {
        config: Some(std::path::PathBuf::from("team.toml")),
        ..standard(&root)
    };
    let error = run(&options).expect_err("a duplicate id must fail");
    let text = error.to_string();
    assert!(
        text.contains("team.toml") && text.contains("extra.toml"),
        "the diagnostic must name the explicit config and external file, got {text}"
    );
    assert!(
        !text.contains("sloplint.toml"),
        "the diagnostic must not invent the default config path, got {text}"
    );
}

#[cfg(unix)]
#[test]
fn audit_custom_files_a_duplicate_id_across_files_names_both_sources() {
    let (_tmp, root) = tempdir();
    write(&root, "src/main.rs", "fn main() { foo(); }\nfn foo() {}\n");
    write(&root, "one.toml", &custom_rule("custom/twice"));
    write(&root, "two.toml", &custom_rule("custom/twice"));
    write(
        &root,
        "sloplint.toml",
        "[project]\ncustom_rule_files = [\"one.toml\", \"two.toml\"]\n",
    );
    let error = run(&standard(&root)).expect_err("a duplicate id must fail");
    let text = error.to_string();
    assert!(
        text.contains("one.toml") && text.contains("two.toml"),
        "the diagnostic must name both files, got {text}"
    );
    let RunError::Config(source) = &error else {
        panic!("expected a config error, got {error}");
    };
    assert!(
        matches!(source, ConfigError::CustomRule { id, .. } if id == "custom/twice"),
        "the diagnostic must name the duplicate id, got {source}"
    );
}
