use sloplint_core::facts::Barrel;
use tree_sitter::Node;

use crate::hooks::{Cx, trimmed};

/// A file holding only comments and one unconditional `@_exported import M`
/// of a whole module. The candidate is the module name `M`; the pipeline
/// replaces it with the source of the SwiftPM target that defines `M`, or
/// drops it.
pub(super) fn barrel(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<Barrel> {
    let [import] = parts(root)[..] else {
        return None;
    };
    let [modifiers, keyword, path] = parts(import)[..] else {
        return None;
    };
    let [attribute] = parts(modifiers)[..] else {
        return None;
    };
    let [at, name] = parts(attribute)[..] else {
        return None;
    };
    let [module] = parts(path)[..] else {
        return None;
    };
    let reexport = import.kind() == "import_declaration"
        && modifiers.kind() == "modifiers"
        && keyword.kind() == "import"
        && path.kind() == "identifier"
        && at.kind() == "@"
        && name.kind() == "user_type"
        && trimmed(cx, name) == "_exported"
        && module.kind() == "simple_identifier";
    reexport.then(|| Barrel {
        targets: vec![vec![trimmed(cx, module).to_owned()]],
    })
}

fn parts(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .filter(|child| !child.is_extra())
        .collect()
}

#[cfg(test)]
mod tests {
    use sloplint_core::lang::Lang;
    use sloplint_core::role::CodeRole;

    use crate::{CustomRules, FileInput, Parsers, analyze};

    fn candidates(source: &str) -> Option<Vec<Vec<String>>> {
        let input = FileInput {
            lang: Lang::Swift,
            path: "Sources/Front/API.swift",
            source,
            role: CodeRole::Library,
        };
        let rules = CustomRules::compile(&[]).expect("empty rule set");
        let analysis = analyze(&mut Parsers::new(), &input, &rules);
        assert_eq!(analysis.parse_error, None, "{source}");
        analysis.facts.barrel.map(|barrel| barrel.targets)
    }

    #[test]
    fn only_a_lone_whole_module_reexport_is_a_candidate() {
        for source in [
            "@_exported import Leaf\n",
            "// forwards\n/* Leaf */\n@_exported import Leaf // all of it\n",
        ] {
            assert_eq!(
                candidates(source),
                Some(vec![vec!["Leaf".to_owned()]]),
                "{source}"
            );
        }
        for source in [
            "import Leaf\n",
            "@_exported import Leaf\npublic struct Extra {}\n",
            "@_exported import Leaf\n@_exported import Core\n",
            "#if os(macOS)\n@_exported import Leaf\n#endif\n",
            "@_exported import struct Leaf.LeafToken\n",
            "@_exported import Leaf.Sub\n",
            "@_exported @preconcurrency import Leaf\n",
            "@_implementationOnly import Leaf\n",
        ] {
            assert_eq!(candidates(source), None, "{source}");
        }
    }
}
