use std::collections::BTreeSet;

use crate::lang::Lang;

/// Which ecosystem a manifest file belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManifestKind {
    JavaScript,
    Python,
    Dart,
}

fn manifest_kind_for(lang: Lang) -> Option<ManifestKind> {
    match lang {
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => Some(ManifestKind::JavaScript),
        Lang::Python => Some(ManifestKind::Python),
        Lang::Dart => Some(ManifestKind::Dart),
        _ => None,
    }
}

pub fn package_scope(
    lang: Lang,
    path: &str,
    manifests: &BTreeSet<(ManifestKind, String)>,
) -> (String, bool) {
    if let Some(kind) = manifest_kind_for(lang)
        && let Some(key) = nearest_manifest(path, manifests, kind)
    {
        return (key, true);
    }
    (legacy_package_key(lang, path), false)
}

fn nearest_manifest(
    path: &str,
    manifests: &BTreeSet<(ManifestKind, String)>,
    kind: ManifestKind,
) -> Option<String> {
    if manifests.is_empty() {
        return None;
    }
    let mut key = (
        kind,
        path.rsplit_once('/').map_or("", |(dir, _)| dir).to_owned(),
    );
    loop {
        if manifests.contains(&key) {
            return Some(key.1);
        }
        if key.1.is_empty() {
            return None;
        }
        key.1.truncate(key.1.rfind('/').unwrap_or(0));
    }
}

fn legacy_package_key(lang: Lang, path: &str) -> String {
    match lang {
        Lang::Rust => {
            let mut parts = path.split('/');
            if parts.next() == Some("crates")
                && let Some(name) = parts.next()
                && !name.is_empty()
                && parts.next().is_some()
            {
                return ["crates", name].join("/");
            }
            String::new()
        }
        Lang::Go | Lang::Logos => match path.rfind('/') {
            Some(i) => path[..i].to_string(),
            None => String::new(),
        },
        _ => match path.find('/') {
            Some(i) => path[..i].to_string(),
            None => String::new(),
        },
    }
}
