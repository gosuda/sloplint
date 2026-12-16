use sloplint_core::facts::logos::{Access, Accessor, Claim, Contract, PropertyFile, Requirement};
use sloplint_core::facts::{FileFacts, NamedSite};
use sloplint_core::finding::source_column;
use tree_sitter::Node;

use crate::hooks::{child_by_field, first_of_kind, has_child_kind, pos_of};

pub(crate) fn collect(root: Node<'_>, facts: &FileFacts<'_>) -> Option<Box<PropertyFile>> {
    let header = first_of_kind(root, &["package_clause"])?;
    let package = first_of_kind(header, &["package_identifier"])?;
    let mut file = PropertyFile {
        package: facts.source[package.byte_range()].into(),
        ..PropertyFile::default()
    };
    let mut cursor = root.walk();
    for item in root.named_children(&mut cursor) {
        match item.kind() {
            "type_declaration" => {
                let mut types = item.walk();
                for spec in item.named_children(&mut types) {
                    declaration(facts, spec, &mut file);
                }
            }
            "method_declaration" => file.accessors.extend(accessor(facts.source, item)),
            _ => {}
        }
    }
    (!file.contracts.is_empty()
        || !file.claims.is_empty()
        || !file.accessors.is_empty()
        || !file.aliases.is_empty()
        || !file.embedded.is_empty()
        || !file.parents.is_empty())
    .then(|| Box::new(file))
}

fn declaration(facts: &FileFacts<'_>, spec: Node<'_>, file: &mut PropertyFile) {
    let (Some(name), Some(ty)) = (child_by_field(spec, "name"), child_by_field(spec, "type"))
    else {
        return;
    };
    let source = facts.source;
    let owner = &source[name.byte_range()];
    let generic = child_by_field(spec, "type_parameters").is_some();
    match (spec.kind(), ty.kind()) {
        ("type_alias", "type_identifier") if !generic => {
            file.aliases
                .push((owner.into(), source[ty.byte_range()].into()));
        }
        ("type_spec", "interface_type") => interface(source, ty, spec, file),
        ("type_spec", "struct_type") => structure(facts, ty, spec, file),
        _ => {}
    }
}

fn interface(source: &str, ty: Node<'_>, spec: Node<'_>, file: &mut PropertyFile) {
    let Some(name) = child_by_field(spec, "name") else {
        return;
    };
    let owner = &source[name.byte_range()];
    let mut pure =
        child_by_field(spec, "type_parameters").is_none() && !owner.starts_with(char::is_uppercase);
    let mut requirements = Vec::new();
    let mut cursor = ty.walk();
    for item in ty.named_children(&mut cursor).filter(|n| !n.is_extra()) {
        if item.kind() == "type_elem"
            && let Some(parent) = simple_name(source, item)
        {
            file.parents.push((owner.into(), parent));
        }
        if let Some(property) = requirement(source, item) {
            requirements.push(property);
        } else {
            pure = false;
        }
    }
    if pure && !requirements.is_empty() {
        file.contracts.push(Contract {
            name: owner.into(),
            requirements,
        });
    }
}

fn requirement(source: &str, item: Node<'_>) -> Option<Requirement> {
    if item.kind() != "property_elem" {
        return None;
    }
    let name = child_by_field(item, "name")?;
    let ty = child_by_field(item, "type")?;
    Some(Requirement {
        name: source[name.byte_range()].into(),
        ty: (ty.kind() == "type_identifier").then(|| source[ty.byte_range()].into())?,
        writable: !has_child_kind(item, "const"),
    })
}

fn simple_name(source: &str, mut ty: Node<'_>) -> Option<Box<str>> {
    while matches!(
        ty.kind(),
        "pointer_type" | "parenthesized_type" | "type_elem"
    ) {
        if ty.named_child_count() != 1 {
            return None;
        }
        ty = ty.named_child(0)?;
    }
    (ty.kind() == "type_identifier").then(|| source[ty.byte_range()].into())
}

fn structure(facts: &FileFacts<'_>, ty: Node<'_>, spec: Node<'_>, file: &mut PropertyFile) {
    let Some(name) = child_by_field(spec, "name") else {
        return;
    };
    let mut claim = Claim {
        owner: facts.source[name.byte_range()].into(),
        generic: child_by_field(spec, "type_parameters").is_some(),
        interfaces: Vec::new(),
        fields: Vec::new(),
    };
    let mut cursor = ty.walk();
    for child in ty.named_children(&mut cursor) {
        if child.kind() == "field_declaration_list" {
            let mut members = child.walk();
            for field in child.named_children(&mut members) {
                collect_field(facts.source, field, &mut file.embedded, &mut claim);
            }
        } else if let Some(name) = simple_name(facts.source, child) {
            let pos = pos_of(child);
            claim.interfaces.push(NamedSite {
                name,
                line: pos.line,
                column: source_column(&facts.line_starts, facts.source, pos),
            });
        }
    }
    if !claim.interfaces.is_empty() {
        file.claims.push(claim);
    }
}

fn collect_field(source: &str, field: Node<'_>, embedded: &mut Vec<Box<str>>, claim: &mut Claim) {
    let Some(ty) = child_by_field(field, "type") else {
        return;
    };
    if child_by_field(field, "name").is_none() {
        embedded.extend(simple_name(source, ty));
    } else if !claim.interfaces.is_empty() && ty.kind() == "type_identifier" {
        let mut cursor = field.walk();
        for name in field.children_by_field_name("name", &mut cursor) {
            claim.fields.push((
                source[name.byte_range()].into(),
                source[ty.byte_range()].into(),
            ));
        }
    }
}

fn parameter(list: Node<'_>) -> Option<Node<'_>> {
    let param = first_of_kind(list, &["parameter_declaration"])?;
    let mut cursor = list.walk();
    if list
        .named_children(&mut cursor)
        .filter(|n| !n.is_extra())
        .count()
        != 1
        || param
            .children_by_field_name("name", &mut param.walk())
            .count()
            > 1
    {
        return None;
    }
    child_by_field(param, "type")
}

fn accessor(source: &str, method: Node<'_>) -> Option<Accessor> {
    let receiver = parameter(child_by_field(method, "receiver")?)?;
    let method_name = &source[child_by_field(method, "name")?.byte_range()];
    let params = child_by_field(method, "parameters")?;
    let (name, ty, access) = match child_by_field(method, "result") {
        Some(result) if params.named_child_count() == 0 => {
            let ty = if result.kind() == "parameter_list" {
                parameter(result)?
            } else {
                result
            };
            (method_name, ty, Access::Read)
        }
        None => (
            method_name.strip_prefix("Set")?,
            parameter(params)?,
            Access::Write,
        ),
        _ => return None,
    };
    if ty.kind() != "type_identifier" {
        return None;
    }
    Some(Accessor {
        owner: simple_name(source, receiver)?,
        name: name.into(),
        ty: source[ty.byte_range()].into(),
        access,
    })
}
