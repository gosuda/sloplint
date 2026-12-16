use sloplint_core::facts::Barrel;
use tree_sitter::Node;

use crate::hooks::{Cx, child_by_field, named_children, text};

pub(super) fn barrel(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<Barrel> {
    let directory = cx
        .path
        .strip_suffix(".h")?
        .rsplit_once('/')
        .map_or("", |(dir, _)| dir);
    let mut targets = Vec::new();
    for node in named_children(root) {
        match node.kind() {
            "comment" | "module_import" => {}
            "preproc_include" => {
                let path = child_by_field(node, "path")?;
                match path.kind() {
                    "system_lib_string" => {}
                    "string_literal" => {
                        targets.push(vec![local_header(directory, text(cx, path))?])
                    }
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
    (!targets.is_empty()).then_some(Barrel { targets })
}

fn local_header(directory: &str, literal: &str) -> Option<String> {
    let relative = literal
        .strip_prefix('"')?
        .strip_suffix('"')
        .filter(|path| !path.starts_with('/'))?;
    let mut parts: Vec<&str> = directory.split_terminator('/').collect();
    for segment in relative.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(segment),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use sloplint_core::lang::Lang;
    use sloplint_core::role::CodeRole;

    use crate::{CustomRules, FileInput, Parsers, analyze};

    fn candidates(lang: Lang, path: &str, source: &str) -> Option<Vec<Vec<String>>> {
        let input = FileInput {
            lang,
            path,
            source,
            role: CodeRole::Library,
        };
        let rules = CustomRules::compile(&[]).expect("empty rule set");
        let analysis = analyze(&mut Parsers::new(), &input, &rules);
        assert_eq!(analysis.parse_error, None, "{source}");
        assert_eq!(analysis.facts.lang, Lang::ObjC, "{source}");
        analysis.facts.barrel.map(|barrel| barrel.targets)
    }

    #[test]
    fn quoted_imports_of_an_import_only_header_resolve_from_its_directory() {
        let source = "// Kit surface\n@import Foundation;\n#import \"Detail/Engine.h\"\n#include \"../Shared/Session.h\"\n#import \"./Clock.h\"\n#import <UIKit/UIKit.h>\n";
        assert_eq!(
            candidates(Lang::C, "Public/Core.h", source),
            Some(vec![
                vec!["Public/Detail/Engine.h".to_owned()],
                vec!["Shared/Session.h".to_owned()],
                vec!["Public/Clock.h".to_owned()],
            ]),
            "a quoted import is searched first beside the importing header"
        );
    }

    #[test]
    fn declarations_conditions_or_unresolvable_imports_make_no_umbrella() {
        for source in [
            "@import Foundation;\n#import \"Engine.h\"\n@interface Registry : NSObject\n@end\n",
            "@import Foundation;\n#if USE_ENGINE\n#import \"Engine.h\"\n#endif\n",
            "@import Foundation;\n#import <Foundation/Foundation.h>\n",
            "@import Foundation;\n#import ENGINE_HEADER\n",
            "@import Foundation;\n#import @\"Engine.h\"\n",
            "@import Foundation;\n#import \"/usr/include/Engine.h\"\n",
            "@import Foundation;\n#import \"../../Engine.h\"\n",
        ] {
            assert_eq!(
                candidates(Lang::C, "Public/Core.h", source),
                None,
                "{source}"
            );
        }
        assert_eq!(
            candidates(
                Lang::ObjC,
                "Public/Core.m",
                "@import Foundation;\n#import \"Engine.h\"\n"
            ),
            None,
            "an implementation file is never imported, so it re-exports nothing"
        );
    }
}
