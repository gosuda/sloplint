use std::collections::HashMap;

use super::{Analyzed, Lang, Links, Pipeline};
use crate::fileio::read_capped_string;

pub(super) fn resolve_exports(pipe: &Pipeline<'_>, files: &mut [Analyzed]) {
    let mut packages = HashMap::new();
    for file in files {
        let facts = &mut file.output.world;
        if facts.lang != Lang::Dart {
            continue;
        }
        let Some(exports) = &mut facts.barrel else {
            continue;
        };
        let dir = facts.package.as_str();
        for candidates in exports {
            let local = candidates.iter_mut().all(|target| {
                let Some(uri) = target.strip_prefix("package:") else {
                    return true;
                };
                if !facts.package_from_manifest {
                    return false;
                }
                let name = packages
                    .entry(dir)
                    .or_insert_with(|| package_name(pipe, dir));
                let Some(path) = local_export(uri, name.as_deref()) else {
                    return false;
                };
                *target = if dir.is_empty() {
                    format!("lib/{path}")
                } else {
                    format!("{dir}/lib/{path}")
                };
                true
            });
            if !local {
                candidates.clear();
            }
        }
    }
}

fn local_export<'a>(uri: &'a str, name: Option<&str>) -> Option<&'a str> {
    let (package, path) = uri.split_once('/')?;
    if package != name? || path.contains(['\\', '?', '#', '%', ':']) {
        return None;
    }
    path.split('/')
        .all(|part| !matches!(part, "" | "." | ".."))
        .then_some(path)
}

fn package_name(pipe: &Pipeline<'_>, dir: &str) -> Option<String> {
    let path = pipe.root.join(dir).join("pubspec.yaml");
    let source =
        read_capped_string(&path, pipe.config.project.max_file_bytes, Links::NoFollow).ok()?;
    let mut names = source
        .trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| {
            let (key, value) = line.split_once(':')?;
            matches!(key.trim_end(), "name" | "'name'" | "\"name\"")
                .then_some(value)
                .filter(|value| value.is_empty() || value.starts_with(char::is_whitespace))
        });
    let value = names.next()?.split('#').next()?.trim();
    let name = match value.as_bytes().first()? {
        b'\'' => value.strip_prefix('\'')?.strip_suffix('\'')?,
        b'"' => value.strip_prefix('"')?.strip_suffix('"')?,
        _ => value,
    };
    if names.next().is_some() || !matches!(name.as_bytes().first()?, b'a'..=b'z' | b'_') {
        return None;
    }
    name.bytes()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        .then(|| name.to_owned())
}
