mod statement;

use crate::config::Strictness;
use crate::facts::{FileFacts, Function};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{RolePolicy, Shift};
use crate::rules::{
    Build, EmptyOptions, Family, FileRule, Preset, RuleInfo, Settings, parse_options,
};
use crate::text::identifier_words;

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "slop/not-implemented-stub",
    family: Family::Slop,
    summary: "functions whose whole body says it is not implemented",
    why: "A stub that only fails at run time passes the build and hides the missing work.",
    confidence: Confidence::Low,
    roles: RolePolicy {
        entry: Shift::Keep,
        test: Shift::Off,
        support: Shift::Off,
        bench: Shift::Off,
        example: Shift::Off,
    },
    preset,
    build: Build::File(build),
};

fn preset(strictness: Strictness) -> Preset {
    Preset {
        level: match strictness {
            Strictness::Minimal | Strictness::Basic | Strictness::Standard => Level::Off,
            Strictness::Strict => Level::At(Severity::Info),
        },
        options: toml::Table::new(),
    }
}

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    parse_options::<EmptyOptions>(options)?;
    Ok(Box::new(NotImplementedStub))
}

struct NotImplementedStub;

impl FileRule for NotImplementedStub {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        for function in &facts.functions {
            // A function named for the phrase is the helper that raises it.
            if function.in_test || function.is_trait_item || says(function.name) {
                continue;
            }
            let Some(statement) = statement::sole(facts, function) else {
                continue;
            };
            if admits(&statement, facts.lang, function.is_method) {
                out.push(Finding::at(
                    facts,
                    function.pos,
                    INFO.id,
                    Severity::Info,
                    format!(
                        "{} only reports that it is not implemented",
                        label(function)
                    ),
                    "implement it, or remove it until the behavior exists".to_owned(),
                ));
            }
        }
    }
}

fn label(function: &Function<'_>) -> String {
    if function.name.is_empty() {
        format!("anonymous function at line {}", function.pos.line)
    } else {
        format!("`{}`", function.name)
    }
}

const PHRASES: [&[&str]; 7] = [
    &["not", "implemented"],
    &["not", "yet", "implemented"],
    &["unimplemented"],
    &["notimplemented"],
    &["implement", "me"],
    &["not", "supported", "yet"],
    &["not", "yet", "supported"],
];

const CALLEES: [&[&str]; 5] = [
    &["unimplemented"],
    &["notimplemented"],
    &["not", "implemented"],
    &["not", "yet", "implemented"],
    &["not", "implemented", "yet"],
];

fn says(text: &str) -> bool {
    let words: Vec<String> = identifier_words(text).collect();
    PHRASES.iter().any(|phrase| {
        words
            .windows(phrase.len())
            .any(|window| window.iter().eq(phrase.iter()))
    })
}

fn todo_note(text: &str) -> bool {
    text.trim().strip_prefix("TODO").is_some_and(|rest| {
        matches!(rest, "" | "." | "!")
            || rest.starts_with([':', '('])
            || rest.to_lowercase().starts_with(" implement")
    })
}

fn marks(callee: &str) -> bool {
    let last = callee.rsplit(['.', ':']).next().unwrap_or_default();
    matches!(last, "TODO" | "todo!")
        || CALLEES
            .iter()
            .any(|words| identifier_words(last).eq(words.iter().copied()))
}

/// A capitalized callee builds a value. A macro such as `Fail!` does not.
/// Go and C# capitalize functions too, and C# builds only with `new`.
fn constructs(lang: Lang, callee: &str) -> bool {
    let last = callee.rsplit(['.', ':']).next().unwrap_or_default();
    !matches!(lang, Lang::Go | Lang::CSharp)
        && last.starts_with(char::is_uppercase)
        && !last.ends_with('!')
}

fn admits(statement: &str, lang: Lang, method: bool) -> bool {
    if statement == "???" {
        return true;
    }
    let lower = statement.to_lowercase();
    let raises = ["throw", "raise"].iter().any(|keyword| {
        lower
            .strip_prefix(keyword)
            .is_some_and(|rest| rest.starts_with([' ', '(']))
    });
    if raises {
        let parts = statement::parts(statement);
        let named = parts.names.iter().any(|name| says(name));
        // Python and Ruby declare an abstract method by raising a bare error class.
        let abstract_idiom = method && matches!(lang, Lang::Python | Lang::Ruby);
        return quotes(&parts) || named && !abstract_idiom;
    }
    let returned = statement.strip_prefix("return ").map(statement::last_value);
    let parts = statement::parts(returned.unwrap_or(statement));
    let Some(callee) = parts.callees.first().filter(|_| parts.call) else {
        return false;
    };
    let quoted = quotes(&parts) && !constructs(lang, callee);
    if returned.is_some() {
        // A name beside the literal makes the function a message builder.
        let path = callee.split(['.', ':']).filter(|name| !name.is_empty());
        return quoted && parts.names.len() == path.count();
    }
    quoted || parts.callees.iter().any(|callee| marks(callee))
}

fn quotes(parts: &statement::Parts<'_>) -> bool {
    parts
        .strings
        .iter()
        .any(|text| says(text) || todo_note(text))
}

#[cfg(test)]
mod tests {
    use super::admits;
    use crate::lang::Lang;

    fn stub(statement: &str) -> bool {
        admits(statement, Lang::Kotlin, false)
    }

    #[test]
    fn raising_forms_admit() {
        for statement in [
            "throw new UnsupportedOperationException(\"Not implemented yet\")",
            "throw new Error('Method not implemented.')",
            "throw new NotImplementedException()",
            "throw UnimplementedError()",
            "raise NotImplementedError",
            "raise NotImplementedError(\"save is not implemented yet\")",
            "throw new Error(\"TODO\")",
            "throw new IllegalStateException(\"Not supported yet.\")",
            "throw logger.notImplementedYet(\"SubjectConfirmationData\")",
        ] {
            assert!(stub(statement), "{statement}");
        }
    }

    #[test]
    fn call_forms_admit() {
        for statement in [
            "todo!()",
            "unimplemented!(\"later\")",
            "TODO(\"Not yet implemented\")",
            "TODO()",
            "panic(\"not implemented\")",
            "fatalError(\"not implemented\")",
            "Err(Status::unimplemented(\"soon\"))",
            "Box::pin(async { todo!() })",
            "panic!(\"flush is not implemented\")",
            "logger.warn(\"reviewers are not implemented yet\")",
            "???",
        ] {
            assert!(stub(statement), "{statement}");
        }
    }

    #[test]
    fn returned_fixed_messages_admit() {
        for statement in [
            "return errors.New(\"not implemented\")",
            "return nil, errors.New(\"not implemented\")",
            "return 0, \"\", fmt.Errorf(\"TODO: implement\")",
        ] {
            assert!(admits(statement, Lang::Go, false), "{statement}");
        }
        for statement in [
            "return fmt.Errorf(\"%s is not implemented\", feature)",
            "return S3SelectSql.notImplemented(\"timestamps\")",
            "return \"Rollback is not implemented for \" + type",
            "return \"not implemented\"",
            "return new IllegalStateException(\"not implemented\")",
            "return NotImplemented",
            "return errors.New(\"not implemented\"), nil",
        ] {
            assert!(!admits(statement, Lang::Go, false), "{statement}");
        }
    }

    #[test]
    fn a_capitalized_callee_constructs_outside_go_and_csharp() {
        for statement in [
            "IllegalStateException(\"$what is not implemented\")",
            "return IllegalStateException(\"not implemented\")",
            "return java.lang.IllegalStateException(\"not implemented\")",
            "errors.StoreError(\"not implemented\")",
            "Err(\"flush is not implemented\".to_string())",
        ] {
            assert!(!stub(statement), "{statement}");
        }
        for (lang, statement) in [
            (
                Lang::Go,
                "http.Error(w, \"Not implemented\", http.StatusNotImplemented)",
            ),
            (Lang::Go, "return NewError(\"not implemented\")"),
            (Lang::Go, "log.Println(\"TODO: write to disk\")"),
            (Lang::CSharp, "Console.WriteLine(\"not implemented\")"),
            (Lang::Rust, "Fail!(\"not implemented\")"),
        ] {
            assert!(admits(statement, lang, false), "{statement}");
        }
    }

    #[test]
    fn implemented_bodies_stay_silent() {
        for statement in [
            "new Error(`${method}() is not implemented`)",
            "self.status == Status::Unimplemented",
            "self.feature.is_unimplemented()",
            "self.todo.clone()",
            "todo(text)",
            "render(\"todo.html\")",
            "navigate(\"todo\")",
            "items.to_vec()",
            "throw new UnsupportedOperationException()",
            "throw new Error(\"cannot implement edge cases here\")",
            "raise ArgumentError, \"todo_list is empty\"",
            "lazy { TODO() }",
        ] {
            assert!(!stub(statement), "{statement}");
        }
    }

    #[test]
    fn bare_error_class_is_the_abstract_idiom() {
        for lang in [Lang::Python, Lang::Ruby] {
            assert!(!admits("raise NotImplementedError", lang, true));
            assert!(admits("raise NotImplementedError", lang, false));
            assert!(!admits(
                "raise NotImplementedError, \"The base class is not for direct use\"",
                lang,
                true
            ));
            assert!(admits(
                "raise NotImplementedError(\"not implemented yet\")",
                lang,
                true
            ));
        }
        assert!(admits("throw NotImplementedError()", Lang::Kotlin, true));
    }
}
