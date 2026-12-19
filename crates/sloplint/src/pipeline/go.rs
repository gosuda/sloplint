use std::collections::{HashMap, HashSet};

use sloplint_core::facts::NamedSite;
use sloplint_core::facts::implementation::{Implementation, MethodContract, Methods};

use super::Analyzed;

pub(super) fn resolve_assertions(files: &mut [Analyzed]) {
    let mut packages = HashMap::new();
    for file in files {
        let Some(Implementation::Go(methods)) = &file.output.implementation else {
            continue;
        };
        let world = &mut file.output.world;
        let key = (world.package.as_str(), methods.package.as_ref());
        let package = packages.entry(key).or_insert_with(Package::default);
        package.add(methods, &mut world.impls);
    }
    for package in packages.into_values() {
        package.resolve();
    }
}

type Assertion<'a> = (&'a [(NamedSite, Box<str>)], &'a mut Vec<NamedSite>);

#[derive(Default)]
struct Package<'a> {
    uncertain: bool,
    contracts: HashMap<&'a str, &'a MethodContract>,
    receivers: HashMap<&'a str, HashSet<&'a str>>,
    assertions: Vec<Assertion<'a>>,
}

impl<'a> Package<'a> {
    fn add(&mut self, file: &'a Methods, sites: &'a mut Vec<NamedSite>) {
        self.uncertain |= file.uncertain;
        if self.uncertain {
            return;
        }
        for contract in &file.contracts {
            self.uncertain |= self.contracts.insert(&contract.name, contract).is_some();
        }
        for (name, receiver) in &file.receivers {
            self.receivers.entry(name).or_default().insert(receiver);
        }
        if !file.assertions.is_empty() {
            self.assertions.push((&file.assertions, sites));
        }
    }

    fn resolve(self) {
        if self.uncertain || self.assertions.is_empty() {
            return;
        }
        let mut seen = HashSet::new();
        for (assertions, sites) in self.assertions {
            for (site, owner) in assertions {
                let name = site.name.as_ref();
                if let Some(contract) = self.contracts.get(name)
                    && seen.insert((name, owner))
                    && sole_receiver(&self.receivers, contract, owner)
                {
                    sites.push(site.clone());
                }
            }
        }
    }
}

fn sole_receiver(
    receivers: &HashMap<&str, HashSet<&str>>,
    contract: &MethodContract,
    owner: &str,
) -> bool {
    let methods = &contract.private_methods;
    let Some(candidates) = methods
        .iter()
        .filter_map(|name| receivers.get(name.as_ref()))
        .min_by_key(|set| set.len())
    else {
        return false;
    };
    let mut matched = candidates.iter().copied().filter(|candidate| {
        methods.iter().all(|name| {
            receivers
                .get(name.as_ref())
                .is_some_and(|owners| owners.contains(candidate))
        })
    });
    matched.next() == Some(owner) && matched.next().is_none()
}
