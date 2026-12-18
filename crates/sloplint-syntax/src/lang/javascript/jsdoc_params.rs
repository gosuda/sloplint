use std::collections::HashMap;

use sloplint_core::facts::{Param, PrimitiveKind};

fn annotation(line: &str) -> Option<(&str, &str)> {
    let mut fields = line.trim_start().splitn(2, '}');
    let ty = fields.next()?.strip_prefix('{')?.trim();
    let name = fields.next()?.split_whitespace().next()?;
    if let Some(optional) = name.strip_prefix('[') {
        let name = optional.strip_suffix(']')?.split('=').next()?;
        return Some((name, ""));
    }
    Some((name, ty))
}

fn entries(doc: &str) -> Option<HashMap<&str, &str>> {
    let mut found = HashMap::new();
    for raw in doc.strip_prefix("/**")?.strip_suffix("*/")?.lines() {
        let line = raw.trim_start().trim_start_matches('*').trim_start();
        let mut words = line.splitn(2, char::is_whitespace);
        match words.next()? {
            "@overload" => return None,
            "@param" => {
                let (name, ty) = annotation(words.next()?)?;
                if found.insert(name, ty).is_some() {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some(found)
}

pub(super) fn apply_jsdoc_params<'s>(params: &mut [Param<'s>], doc: &[&'s str]) {
    let Some(&last) = doc.last() else { return };
    if params.is_empty() || params.iter().any(|p| p.is_variadic) || !last.starts_with("/**") {
        return;
    }
    let Some(entries) = entries(last) else { return };
    let mut seen = std::collections::HashSet::with_capacity(params.len());
    if entries.len() != params.len()
        || !params
            .iter()
            .all(|p| seen.insert(p.name) && entries.contains_key(p.name))
    {
        return;
    }
    for param in params {
        let ty = entries[param.name];
        param.primitive_kind = match ty {
            "string" => PrimitiveKind::Str,
            "number" | "bigint" => PrimitiveKind::Int,
            "boolean" => PrimitiveKind::Bool,
            _ => continue,
        };
        param.ty = Some(ty);
    }
}
