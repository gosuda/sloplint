use std::collections::{HashMap, HashSet};

use super::{Declaration, Declarations, TypeSite};
use crate::facts::{TypeModule, TypeSource};
use crate::lang::Lang;

#[derive(Default)]
pub(super) struct Classifiers<'a> {
    segments: HashMap<(usize, &'a str), usize>,
    nested: HashMap<usize, Option<TypeSite<'a>>>,
}

impl<'a> Classifiers<'a> {
    fn child(&mut self, owner: usize, name: &'a str) -> usize {
        let next = self.segments.len() + 1;
        *self.segments.entry((owner, name)).or_insert(next)
    }

    pub(super) fn register(&mut self, path: &'a str, module: &'a TypeModule) {
        if !matches!(
            module.sources.first(),
            Some(TypeSource::KotlinNested { .. })
        ) {
            return;
        }
        let mut package = 0;
        for part in module.package.split_terminator('.') {
            package = self.child(package, part);
        }
        let mut owners = Vec::with_capacity(module.declarations.len() + module.sources.len());
        for declaration in &module.declarations {
            owners.push(self.child(package, &declaration.name));
        }
        let site = TypeSite {
            path,
            module,
            sources: &[],
            symbol: None,
        };
        for source in &module.sources {
            let TypeSource::KotlinNested { owner, name } = source else {
                return;
            };
            let Some(&parent) = owners.get(*owner) else {
                return;
            };
            let id = self.child(parent, name);
            owners.push(id);
            self.nested
                .entry(id)
                .and_modify(|site| *site = None)
                .or_insert(Some(site));
        }
    }

    pub(super) fn resolve(self, index: &mut Declarations<'a>, forwarders: &[Declaration<'a>]) {
        if self.nested.is_empty() {
            return;
        }
        let mut requests = HashSet::new();
        for &key in forwarders.iter().filter(|key| key.0 == Lang::Kotlin) {
            let Some(TypeSite {
                sources: [source],
                symbol: Some(symbol),
                ..
            }) = index[&key]
            else {
                continue;
            };
            let package = match source {
                TypeSource::Package(package) => package.as_ref(),
                TypeSource::SamePackage => key.1,
                _ => continue,
            };
            requests.insert((package, symbol));
        }
        for (package, symbol @ (name, _)) in requests {
            let id = package
                .split_terminator('.')
                .chain(name.split('.'))
                .try_fold(0, |owner, part| self.segments.get(&(owner, part)).copied());
            if let Some(&site) = id.and_then(|id| self.nested.get(&id)) {
                index
                    .entry((Lang::Kotlin, package, Some(symbol)))
                    .and_modify(|site| *site = None)
                    .or_insert(site);
            }
        }
    }
}
