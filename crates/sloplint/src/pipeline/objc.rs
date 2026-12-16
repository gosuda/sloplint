use std::collections::{HashMap, HashSet};

use sloplint_core::facts::implementation::Implementation;

use super::Analyzed;

pub(super) fn resolve_protocols(files: &mut [Analyzed]) {
    let mut parents = HashMap::<_, Vec<_>>::new();
    let mut pending = Vec::new();
    let mut declarations = Vec::new();
    for file in files {
        let Some(Implementation::Objc(classes)) = &file.output.implementation else {
            continue;
        };
        let world = &mut file.output.world;
        let package = world.package.as_str();
        for (owner, parent) in &classes.parents {
            parents
                .entry((package, owner.as_ref()))
                .or_default()
                .push(parent.as_ref());
        }
        pending.extend(
            classes
                .implemented
                .iter()
                .map(|name| (package, name.as_ref())),
        );
        if !world.abstractions.is_empty() {
            declarations.push((package, &classes.adopters, &mut world.abstractions));
        }
    }
    if declarations.is_empty() {
        return;
    }
    let mut inherited = HashSet::new();
    while let Some(key) = pending.pop() {
        let Some(bases) = parents.remove(&key) else {
            continue;
        };
        for parent in bases {
            if inherited.insert((key.0, parent)) {
                pending.push((key.0, parent));
            }
        }
    }
    for (package, adopters, protocols) in declarations {
        let ambiguous: HashSet<_> = adopters
            .iter()
            .filter(|(_, owner)| inherited.contains(&(package, owner.as_ref())))
            .map(|(name, _)| name.as_ref())
            .collect();
        protocols.retain(|site| !ambiguous.contains(site.name.as_ref()));
    }
}
