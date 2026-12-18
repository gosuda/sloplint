use std::collections::{HashMap, HashSet};

use sloplint_core::facts::NamedSite;
use sloplint_core::facts::implementation::Implementation;
use sloplint_core::facts::logos::{Access, Claim, Contract, PropertyFile};

use super::Analyzed;

pub(super) fn resolve_properties(files: &mut [Analyzed]) {
    let mut packages = HashMap::new();
    for file in files {
        let Some(Implementation::Logos(props)) = &file.output.implementation else {
            continue;
        };
        let world = &mut file.output.world;
        let key = (world.package.as_str(), props.package.as_ref());
        let package = packages.entry(key).or_insert_with(Package::default);
        package.add(props, &mut world.impls);
    }
    for package in packages.into_values() {
        package.resolve();
    }
}

type Source<'a> = (&'a [Claim], &'a mut Vec<NamedSite>);
type Candidate<'a> = (usize, &'a Claim, &'a NamedSite);
type Member<'a> = (&'a str, &'a str, &'a str, Access);
#[derive(Default)]
struct Package<'a> {
    aliases: HashMap<&'a str, &'a str>,
    contracts: HashMap<&'a str, &'a Contract>,
    embedded: Vec<&'a str>,
    parents: Vec<(&'a str, &'a str)>,
    members: Vec<Member<'a>>,
    sources: Vec<Source<'a>>,
}

impl<'a> Package<'a> {
    fn add(&mut self, file: &'a PropertyFile, sites: &'a mut Vec<NamedSite>) {
        for (alias, target) in &file.aliases {
            self.aliases.insert(alias, target);
        }
        for contract in &file.contracts {
            self.contracts.insert(&contract.name, contract);
        }
        self.embedded
            .extend(file.embedded.iter().map(|name| name.as_ref()));
        self.parents.extend(
            file.parents
                .iter()
                .map(|(owner, parent)| (owner.as_ref(), parent.as_ref())),
        );
        for accessor in &file.accessors {
            self.members.push((
                &accessor.owner,
                &accessor.name,
                &accessor.ty,
                accessor.access,
            ));
        }
        for claim in &file.claims {
            for (field, ty) in &claim.fields {
                self.members.push((&claim.owner, field, ty, Access::Read));
                self.members.push((&claim.owner, field, ty, Access::Write));
            }
        }
        if !file.claims.is_empty() {
            self.sources.push((&file.claims, sites));
        }
    }

    fn resolve(mut self) {
        if self.contracts.is_empty() || self.sources.is_empty() {
            return;
        }
        let mut aliases = Aliases::new(self.aliases);
        discard_promoted(
            &mut self.contracts,
            self.embedded,
            self.parents,
            &mut aliases,
        );
        let members: HashSet<_> = self
            .members
            .into_iter()
            .map(|(owner, field, ty, access)| (owner, field, aliases.canonical(ty), access))
            .collect();
        for (name, row) in candidates(&self.sources, &mut aliases) {
            let (Some((index, claim, site)), Some(contract)) = (row, self.contracts.get(name))
            else {
                continue;
            };
            let complete = contract.requirements.iter().all(|property| {
                let ty = aliases.canonical(&property.ty);
                let provides = |access| {
                    members.contains(&(claim.owner.as_ref(), property.name.as_ref(), ty, access))
                };
                provides(Access::Read) && (!property.writable || provides(Access::Write))
            });
            if complete {
                self.sources[index].1.push(NamedSite {
                    name: name.into(),
                    line: site.line,
                    column: site.column,
                });
            }
        }
    }
}

fn discard_promoted<'a>(
    contracts: &mut HashMap<&'a str, &'a Contract>,
    mut pending: Vec<&'a str>,
    parents: Vec<(&'a str, &'a str)>,
    aliases: &mut Aliases<'a>,
) {
    if pending.is_empty() {
        return;
    }
    let mut bases: HashMap<&str, Vec<&str>> = HashMap::new();
    for (owner, parent) in parents {
        bases.entry(owner).or_default().push(parent);
    }
    while let Some(next) = pending.pop() {
        let name = aliases.canonical(next);
        contracts.remove(name);
        if let Some(parents) = bases.remove(name) {
            pending.extend(parents);
        }
    }
}

fn count_adopter(row: &mut Option<Candidate<'_>>, claim: &Claim) {
    if row.is_some_and(|(_, prior, _)| !std::ptr::eq(prior, claim)) {
        *row = None;
    }
}

fn candidates<'a>(
    sources: &[Source<'a>],
    aliases: &mut Aliases<'a>,
) -> HashMap<&'a str, Option<Candidate<'a>>> {
    let mut single = HashMap::new();
    for (index, (claims, _)) in sources.iter().enumerate() {
        for claim in *claims {
            for target in &claim.interfaces {
                let name = aliases.canonical(&target.name);
                single
                    .entry(name)
                    .and_modify(|row| count_adopter(row, claim))
                    .or_insert((!claim.generic).then_some((index, claim, target)));
            }
        }
    }
    single
}

struct Aliases<'a> {
    direct: HashMap<&'a str, &'a str>,
    path: Vec<&'a str>,
}

impl<'a> Aliases<'a> {
    fn new(direct: HashMap<&'a str, &'a str>) -> Self {
        Self {
            direct,
            path: Vec::new(),
        }
    }

    fn canonical(&mut self, mut name: &'a str) -> &'a str {
        while let Some(next) = self.direct.remove(name) {
            self.path.push(name);
            name = next;
        }
        for alias in self.path.drain(..) {
            self.direct.insert(alias, name);
        }
        name
    }
}
