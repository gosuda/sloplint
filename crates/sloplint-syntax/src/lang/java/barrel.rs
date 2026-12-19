use sloplint_core::facts::Barrel;
use tree_sitter::Node;

use super::COMMENTS;
use crate::hooks::{Cx, child_by_field, has_child_kind, named_children, text};

/// A `module-info.java` whose module body holds only `requires transitive`
/// directives: an aggregator module such as the JDK's `java.se`, which adds
/// nothing of its own and hands its readers the modules it requires (JLS
/// 7.7.1 implied readability). Targets follow the `--module-source-path`
/// pattern form: the one directory of the path named after the module itself
/// stands for the pattern's `*`, so each target is the same path with that
/// directory renamed. An `open` module, any other directive, or a path
/// without exactly one such directory yields no barrel.
pub(super) fn barrel(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<Barrel> {
    let directory = cx.path.strip_suffix("/module-info.java")?;
    let mut declarations = named_children(root)
        .into_iter()
        .filter(|node| node.kind() != "import_declaration" && !COMMENTS.contains(&node.kind()));
    let module = declarations.next()?;
    if module.kind() != "module_declaration"
        || declarations.next().is_some()
        || has_child_kind(module, "open")
    {
        return None;
    }
    let name = module_name(cx, child_by_field(module, "name")?)?;
    let (prefix, suffix) = pattern(directory, &name)?;
    let mut targets = Vec::new();
    for directive in named_children(child_by_field(module, "body")?) {
        if COMMENTS.contains(&directive.kind()) {
            continue;
        }
        if directive.kind() != "requires_module_directive" {
            return None;
        }
        let mut cursor = directive.walk();
        if !directive
            .children_by_field_name("modifiers", &mut cursor)
            .any(|modifier| text(cx, modifier) == "transitive")
        {
            return None;
        }
        let target = module_name(cx, child_by_field(directive, "module")?)?;
        if target == name {
            return None;
        }
        targets.push(vec![format!("{prefix}{target}{suffix}/module-info.java")]);
    }
    (!targets.is_empty()).then_some(Barrel { targets })
}

/// The path around the single directory named `name`, as the text before it
/// (ending in `/` unless empty) and after it (starting with `/` unless empty).
fn pattern<'p>(directory: &'p str, name: &str) -> Option<(&'p str, &'p str)> {
    let mut slot = None;
    let mut start = 0;
    for segment in directory.split('/') {
        let end = start + segment.len();
        if segment == name
            && slot
                .replace((&directory[..start], &directory[end..]))
                .is_some()
        {
            return None;
        }
        start = end + 1;
    }
    slot
}

/// The dotted module name, without the whitespace or comments its source
/// may hold between segments.
fn module_name(cx: &Cx<'_, '_>, mut node: Node<'_>) -> Option<String> {
    let mut parts = Vec::new();
    while node.kind() == "scoped_identifier" {
        parts.push(text(cx, child_by_field(node, "name")?));
        node = child_by_field(node, "scope")?;
    }
    (node.kind() == "identifier").then(|| {
        parts.push(text(cx, node));
        parts.reverse();
        parts.join(".")
    })
}

#[cfg(test)]
mod tests {
    use sloplint_core::lang::Lang;
    use sloplint_core::role::CodeRole;

    use crate::{CustomRules, FileInput, Parsers, analyze};

    fn targets(path: &str, source: &str) -> Option<Vec<Vec<String>>> {
        let input = FileInput {
            lang: Lang::Java,
            path,
            source,
            role: CodeRole::Library,
        };
        let rules = CustomRules::compile(&[]).expect("empty rule set");
        let analysis = analyze(&mut Parsers::new(), &input, &rules);
        assert_eq!(analysis.parse_error, None, "{path}");
        analysis.facts.barrel.map(|barrel| barrel.targets)
    }

    #[test]
    fn targets_replace_the_one_directory_named_after_the_module() {
        let source = "module app.api {\n    requires transitive app.mid;\n    requires static transitive app.core;\n}\n";
        assert_eq!(
            targets("mods/app.api/src/main/java/module-info.java", source),
            Some(vec![
                vec!["mods/app.mid/src/main/java/module-info.java".to_owned()],
                vec!["mods/app.core/src/main/java/module-info.java".to_owned()],
            ])
        );
        for path in [
            "module-info.java",
            "api/module-info.java",
            "app.api/app.api/module-info.java",
            "app.api/Api.java",
        ] {
            assert_eq!(targets(path, source), None, "{path}");
        }
    }
}
