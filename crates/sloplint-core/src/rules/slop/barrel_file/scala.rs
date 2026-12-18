use std::collections::HashMap;

use super::{Lang, TypeModule, TypeSource, WorldFile, eligible};

pub(super) type Targets<'a> = HashMap<(&'a str, &'a str), &'a str>;

#[derive(Default)]
struct Names<'a> {
    segments: HashMap<(usize, &'a str), usize>,
    modules: HashMap<usize, &'a str>,
}

impl<'a> Names<'a> {
    fn register(&mut self, name: &'a str) -> usize {
        let mut parent = 0;
        for segment in name.split_terminator('.') {
            let next = self.segments.len() + 1;
            parent = *self.segments.entry((parent, segment)).or_insert(next);
        }
        parent
    }

    fn scopes(&self, package: &str, ends: &[usize]) -> Option<Vec<usize>> {
        let mut scopes = Vec::with_capacity(ends.len());
        let mut parent = 0;
        let mut start = 0;
        for &end in ends {
            for segment in package.get(start..end)?.split('.') {
                parent = *self.segments.get(&(parent, segment))?;
            }
            scopes.push(parent);
            start = end + 1;
        }
        Some(scopes)
    }

    fn resolve(&self, file: &'a str, module: &'a TypeModule, targets: &mut Targets<'a>) {
        let Some(TypeSource::ScalaScopes(ends)) = module.sources.last() else {
            return;
        };
        let Some(scopes) = self.scopes(&module.package, ends) else {
            return;
        };
        let mut bindings = HashMap::new();
        for source in &module.sources {
            let TypeSource::ScalaRelative(path) = source else {
                continue;
            };
            let mut parts = path.split('.');
            let Some(first) = parts.next() else {
                continue;
            };
            let nearest = bindings.entry(first).or_insert_with(|| {
                scopes
                    .iter()
                    .rev()
                    .find_map(|&scope| self.segments.get(&(scope, first)).copied())
            });
            let Some(root) = nearest.or_else(|| {
                if !path.contains('.') {
                    return None;
                }
                self.segments.get(&(0, first)).copied()
            }) else {
                continue;
            };
            let id = parts.try_fold(root, |parent, part| {
                self.segments.get(&(parent, part)).copied()
            });
            if let Some(name) = id.and_then(|id| self.modules.get(&id)) {
                targets.insert((file, path), name);
            }
        }
    }
}

pub(super) fn targets<'a>(files: &[WorldFile<'a>]) -> Targets<'a> {
    let modules = files
        .iter()
        .filter(|f| f.facts.lang == Lang::Scala && eligible(f))
        .filter_map(|f| Some((f.path, f.facts.type_module.as_ref()?)));
    let mut names = Names::default();
    for (_, module) in modules.clone() {
        if !module.package.is_empty() {
            let id = names.register(&module.package);
            names.modules.insert(id, &module.package);
        }
        for source in &module.sources {
            if let TypeSource::ScalaNamespace(name) = source {
                names.register(name);
            }
        }
    }
    let mut targets = Targets::new();
    for (file, module) in modules {
        names.resolve(file, module, &mut targets);
    }
    targets
}
