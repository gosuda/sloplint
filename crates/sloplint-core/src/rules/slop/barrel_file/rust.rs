use std::collections::{HashMap, HashSet};

use super::eligible;
use crate::facts::{TypeModule, TypeSource};
use crate::lang::Lang;
use crate::rules::WorldFile;

#[derive(Default)]
pub(super) struct Mounts<'a> {
    parents: HashMap<&'a str, &'a str>,
    children: HashMap<(&'a str, &'a str), &'a str>,
}

type Modules<'a> = HashMap<&'a str, &'a TypeModule>;

impl<'a> Mounts<'a> {
    pub(super) fn from_files(files: &[WorldFile<'a>]) -> Self {
        let mut mounts = Self::default();
        let mut modules = Modules::new();
        let mut paths = HashSet::new();
        let mut enabled = HashSet::new();
        for file in files.iter().filter(|file| file.facts.lang == Lang::Rust) {
            paths.insert(file.path);
            if let Some(module) = &file.facts.type_module {
                modules.insert(file.path, module);
                if eligible(file) {
                    enabled.insert(file.path);
                }
            }
        }
        let roots = roots(&modules);
        let owners = reachable_owners(&modules, &roots, &paths);
        let mut active: Vec<_> = roots.into_iter().filter(|p| enabled.contains(p)).collect();
        while let Some(parent) = active.pop() {
            for source in &modules[parent].sources {
                let TypeSource::RustModule { name, path, .. } = source else {
                    continue;
                };
                let path = path.as_ref();
                if owners.get(path) != Some(&Some(parent)) || !enabled.contains(path) {
                    continue;
                }
                mounts.children.insert((parent, name), path);
                mounts.parents.insert(path, parent);
                active.push(path);
            }
        }
        mounts
    }

    pub(super) fn sibling(&self, path: &str, name: &str) -> Option<&'a str> {
        let parent = *self.parents.get(path)?;
        self.children.get(&(parent, name)).copied()
    }
}

fn roots<'a>(modules: &Modules<'a>) -> HashSet<&'a str> {
    let mut roots: HashSet<_> = modules
        .keys()
        .copied()
        .filter(|path| matches!(path.rsplit('/').next(), Some("lib.rs" | "main.rs")))
        .collect();
    for module in modules.values() {
        for source in &module.sources {
            if let TypeSource::RustModule { path, .. } = source {
                roots.remove(path.as_ref());
            }
        }
    }
    roots
}

fn reachable_owners<'a>(
    modules: &Modules<'a>,
    roots: &HashSet<&'a str>,
    paths: &HashSet<&str>,
) -> HashMap<&'a str, Option<&'a str>> {
    let mut owners = HashMap::new();
    let mut pending: Vec<_> = roots.iter().copied().collect();
    while let Some(parent) = pending.pop() {
        for source in &modules[parent].sources {
            let TypeSource::RustModule {
                name,
                path,
                conventional,
            } = source
            else {
                continue;
            };
            let path = path.as_ref();
            if !modules.contains_key(path) {
                continue;
            }
            if *conventional && (!roots.contains(parent) || competing_path(paths, parent, name)) {
                continue;
            }
            owners
                .entry(path)
                .and_modify(|owner| *owner = None)
                .or_insert_with(|| {
                    pending.push(path);
                    Some(parent)
                });
        }
    }
    owners
}

fn competing_path(paths: &HashSet<&str>, parent: &str, name: &str) -> bool {
    let prefix = &parent[..parent.rfind('/').map_or(0, |end| end + 1)];
    paths.contains(format!("{prefix}{name}/mod.rs").as_str())
}
