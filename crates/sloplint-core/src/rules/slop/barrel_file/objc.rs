use std::collections::{HashMap, HashSet};

use super::eligible;
use crate::lang::Lang;
use crate::rules::WorldFile;

pub(super) fn umbrellas<'a>(files: &[WorldFile<'a>]) -> HashSet<&'a str> {
    let mut importers: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut pending = HashMap::new();
    let mut resolved = Vec::new();
    for file in files
        .iter()
        .filter(|file| file.facts.lang == Lang::ObjC && eligible(file))
    {
        let Some(imports) = file.facts.barrel.as_deref() else {
            if !file.facts.definitions.is_empty() {
                resolved.push(file.path);
            }
            continue;
        };
        pending.insert(file.path, imports.len());
        for paths in imports {
            if let [target] = paths.as_slice() {
                importers.entry(target).or_default().push(file.path);
            }
        }
    }
    let mut live = HashSet::new();
    while let Some(path) = resolved.pop() {
        let Some(parents) = importers.remove(path) else {
            continue;
        };
        for parent in parents {
            let count = pending.get_mut(parent).expect("registered umbrella");
            *count -= 1;
            if *count == 0 {
                live.insert(parent);
                resolved.push(parent);
            }
        }
    }
    live
}
