use super::{Declaration, Declarations, Symbol, TypeSite};
use crate::facts::TypeSource;
use crate::lang::Lang;

pub(super) fn symbol(lang: Lang, name: &str) -> Symbol<'_> {
    if lang == Lang::Quint
        && let Some(parts) = name.split_once('.')
    {
        return parts;
    }
    (name, "")
}

pub(super) fn expand<'a>(index: &mut Declarations<'a>, forwarders: &mut Vec<Declaration<'a>>) {
    let mut cursor = 0;
    while let Some(&key) = forwarders.get(cursor) {
        cursor += 1;
        if key.0 != Lang::Quint {
            continue;
        }
        let Some(TypeSite {
            sources: [TypeSource::Package(scope)],
            symbol: Some((owner, member)),
            ..
        }) = index[&key]
        else {
            continue;
        };
        let target = (Lang::Quint, scope.as_ref(), Some((owner, member)));
        if !member.is_empty()
            && !index.contains_key(&target)
            && let Some(site) = project(index, scope, (owner, member))
        {
            index.insert(target, Some(site));
            forwarders.push(target);
        }
    }
}

fn project<'a>(
    index: &Declarations<'a>,
    scope: &'a str,
    (owner, member): Symbol<'a>,
) -> Option<TypeSite<'a>> {
    let prefixes = member
        .match_indices("::")
        .map(|(offset, separator)| member.split_at(offset + separator.len()));
    let mut projected = None;
    for (prefix, suffix) in std::iter::once(("*", member)).chain(prefixes) {
        let Some(candidate) = index.get(&(Lang::Quint, scope, Some((owner, prefix)))) else {
            continue;
        };
        let mut site = (*candidate)?;
        let (module, selected) = site.symbol?;
        if !selected.is_empty() && selected != suffix {
            continue;
        }
        if projected.is_some() {
            return None;
        }
        site.symbol = Some((module, suffix));
        projected = Some(site);
    }
    projected
}
