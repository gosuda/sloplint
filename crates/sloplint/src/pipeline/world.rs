use std::collections::{HashMap, HashSet};
use std::path::Path;

use sloplint_core::Finding;
use sloplint_core::facts::{WorldFacts, package_scope};
use sloplint_core::lang::Lang;
use sloplint_core::rules::WorldFile;
use sloplint_syntax::Analysis;

use super::{Analyzed, Pipeline};

pub(super) fn discard_partial_sites(analysis: &Analysis<'_>, world: &mut WorldFacts) {
    if analysis.partial {
        world.barrel = None;
        world.type_module = None;
        for sites in [
            &mut world.definitions,
            &mut world.abstractions,
            &mut world.impls,
        ] {
            sites.retain(|site| !analysis.tainted.contains(site.line));
        }
    }
}

pub(super) fn discard_incomplete_abstractions<'a>(
    pipe: &Pipeline<'_>,
    files: &mut [Analyzed],
    skipped: impl Iterator<Item = &'a Path>,
) {
    let mut incomplete = HashMap::<Lang, HashSet<String>>::new();
    for path in skipped {
        let rel = path.to_string_lossy();
        #[cfg(windows)]
        let rel = rel.replace('\\', "/");
        if let Some(lang) = Lang::from_path(&rel) {
            let (package, _) = package_scope(lang, &rel, pipe.manifests);
            incomplete
                .entry(lang.namespace())
                .or_default()
                .insert(package);
        }
    }
    if incomplete.is_empty() {
        return;
    }
    for file in files {
        let world = &mut file.output.world;
        if incomplete
            .get(&world.lang.namespace())
            .is_some_and(|packages| packages.contains(&world.package))
        {
            world.abstractions.clear();
        }
    }
}

pub(super) fn findings(pipe: &Pipeline<'_>, analyzed: &[Analyzed]) -> Vec<Finding> {
    let files: Vec<WorldFile<'_>> = analyzed
        .iter()
        .map(|file| WorldFile {
            path: file.rel.as_str(),
            facts: &file.output.world,
            parsed: file.output.parsed,
        })
        .collect();
    pipe.rules.check_world(&files)
}
