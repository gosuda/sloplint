//! Lean type classes as abstractions and the instances that implement them.
//!
//! Only an exact namespace match establishes a local instance. Package-wide
//! counts still use the last segment, so ambiguous references suppress findings.

use std::collections::BTreeMap;

use sloplint_core::facts::{ImplRef, Pos, TypeDef, Visibility};
use tree_sitter::Node;

use super::{FUNCTION_KINDS, barrel::Scopes, field_term};
use crate::hooks::{
    Cx, FileSetKind, TypeHead, child_by_field, last_segment, named_children, pos_of, text,
};

/// A `structure` command spelled `class`.
fn is_class(n: Node<'_>) -> bool {
    n.kind() == "structure" && n.child(0).is_some_and(|keyword| keyword.kind() == "class")
}

fn class_key(name: &str) -> &str {
    last_segment(name, &["."])
}

fn declared_item<'t>(
    cx: &Cx<'_, '_>,
    declaration: Node<'t>,
) -> Option<(Node<'t>, Option<Node<'t>>)> {
    let mut cursor = declaration.walk();
    let mut attributed = false;
    for item in declaration.named_children(&mut cursor) {
        match item.kind() {
            "attributes" => {
                let mut attrs = item.walk();
                attributed = item
                    .children_by_field_name("name", &mut attrs)
                    .any(|name| text(cx, name) == "instance");
            }
            "structure" | "inductive" => return Some((item, None)),
            kind if kind == "instance" || (attributed && FUNCTION_KINDS.contains(&kind)) => {
                return Some((item, field_term(item, "type")));
            }
            "def" | "abbrev"
                if item.field_name_for_child(item.child_count().saturating_sub(1))
                    != Some("body") =>
            {
                return Some((item, None));
            }
            _ => {}
        }
    }
    None
}

/// The class an instance type names: the head of `C args`, seen through
/// parentheses, `@`, explicit universes, `∀` binders, `<|`, and arrows to
/// their result type.
fn class_head(ty: Node<'_>) -> Option<Node<'_>> {
    let mut node = ty;
    loop {
        node = match node.kind() {
            "identifier" => return Some(node),
            "app" => child_by_field(node, "fn")?,
            "forall" => child_by_field(node, "body")?,
            "universe_app" | "explicit_mode" => child_by_field(node, "term")?,
            "paren" => match named_children(node).as_slice() {
                [inner] => *inner,
                _ => return None,
            },
            "binary_op" => match child_by_field(node, "op")?.kind() {
                "→" | "->" => child_by_field(node, "rhs")?,
                "<|" => child_by_field(node, "lhs")?,
                _ => return None,
            },
            _ => return None,
        };
    }
}

fn impl_ref<'s>(cx: &Cx<'_, 's>, class: Node<'_>, pos: Pos) -> ImplRef<'s> {
    ImplRef {
        name: class_key(text(cx, class)),
        pos,
        is_generic: false,
        child_is_abstract: false,
    }
}

/// An implementation of the class `ty` names. A type whose class cannot be
/// read counts toward every name it mentions, so it can only hide a finding.
fn push_instance<'s>(cx: &Cx<'_, 's>, ty: Node<'_>, pos: Pos, out: &mut Vec<ImplRef<'s>>) {
    if let Some(class) = class_head(ty) {
        out.push(impl_ref(cx, class, pos));
        return;
    }
    let mut stack = vec![ty];
    while let Some(node) = stack.pop() {
        if node.kind() == "identifier" {
            out.push(impl_ref(cx, node, pos));
        } else {
            stack.extend(named_children(node));
        }
    }
}

/// The parents a `class` extends, whose instances each instance of it
/// provides, and the classes a `deriving` clause generates instances of.
fn push_clauses<'s>(cx: &Cx<'_, 's>, item: Node<'_>, out: &mut Vec<ImplRef<'s>>) {
    let class = is_class(item);
    let mut clause = "";
    let mut cursor = item.walk();
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        let child = cursor.node();
        if !child.is_named() {
            if matches!(child.kind(), "extends" | "deriving" | "where" | ":=") {
                clause = child.kind();
            }
        } else if class && clause == "extends" && cursor.field_name().is_none() {
            push_instance(cx, child, pos_of(child), out);
        } else if clause == "deriving" && child.kind() == "identifier" {
            out.push(impl_ref(cx, child, pos_of(child)));
        }
        if !cursor.goto_next_sibling() {
            return;
        }
    }
}

/// Implementations one command adds: the class an `instance` or `@[instance]`
/// definition names, the parents of a `class`, and every class a `deriving`
/// clause or command generates an instance of.
pub(crate) fn impls_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    let mut impls = Vec::new();
    if n.kind() == "deriving_cmd" {
        let mut cursor = n.walk();
        for class in n.children_by_field_name("class", &mut cursor) {
            impls.push(impl_ref(cx, class, pos_of(class)));
        }
    } else if let Some((item, instance)) = declared_item(cx, n) {
        if let Some(ty) = instance {
            push_instance(cx, ty, pos_of(item), &mut impls);
        }
        if matches!(item.kind(), "structure" | "inductive" | "def" | "abbrev") {
            push_clauses(cx, item, &mut impls);
        }
    }
    (!impls.is_empty()).then_some(TypeHead {
        def: None,
        impls,
        container: None,
    })
}

struct LocalClass {
    name: Box<str>,
    instanced: bool,
}

/// A duplicate terminal name disqualifies the whole key, even if the
/// second type appears after the instance. Only earlier declarations in
/// the exact lookup namespace can prove which class an instance names.
fn local_instances<'s>(cx: &Cx<'_, 's>) -> Option<Vec<&'s str>> {
    let mut scopes = Scopes::default();
    let mut types: BTreeMap<&str, Option<LocalClass>> = BTreeMap::new();
    let root = cx.root()?;
    let mut cursor = root.walk();
    for command in root.named_children(&mut cursor) {
        if command.kind() != "declaration" {
            scopes.update(cx, command)?;
            continue;
        }
        let Some((item, instance)) = declared_item(cx, command) else {
            continue;
        };
        if matches!(item.kind(), "structure" | "inductive") {
            let name = text(cx, child_by_field(item, "name")?);
            types
                .entry(class_key(name))
                .and_modify(|class| *class = None)
                .or_insert_with(|| {
                    is_class(item).then(|| LocalClass {
                        name: scopes.qualify(name),
                        instanced: false,
                    })
                });
        } else if let Some(head) = instance.and_then(class_head) {
            let name = text(cx, head);
            if let Some(Some(class)) = types.get_mut(class_key(name)) {
                class.instanced |= scopes.matches(name, &class.name);
            }
        }
    }
    Some(
        types
            .into_iter()
            .filter_map(|(key, class)| class.is_some_and(|c| c.instanced).then_some(key))
            .collect(),
    )
}

/// A `class` hidden from importers (`private`, or not `public` in a `module`)
/// is an abstraction, keyed by its last name segment, when its file instances it.
pub(crate) fn type_def<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    name: Node<'_>,
    visibility: Visibility,
) -> TypeDef<'s> {
    let declared = text(cx, name);
    let key = class_key(declared);
    let abstraction = is_class(n)
        && visibility != Visibility::Exported
        && cx
            .file_names(FileSetKind::Type, || {
                local_instances(cx).unwrap_or_default()
            })
            .binary_search(&key)
            .is_ok();
    TypeDef {
        name: if abstraction { key } else { declared },
        pos: pos_of(name),
        visibility,
        abstraction,
    }
}
