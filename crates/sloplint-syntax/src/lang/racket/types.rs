use tree_sitter::Node;

use sloplint_core::facts::{ImplRef, TypeDef, Visibility};

use crate::hooks::{Cx, FileSetKind, TypeHead, pos_of, text};

use super::context::in_non_code;
use super::{code_child, code_children, head_name, module_forms, module_level_list, scope};

const ALL_DEFINED_OUT: &str = "\0all-defined-out";

pub(super) fn typedef<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    if n.kind() != "list" || in_non_code(cx) {
        return None;
    }
    if !scope::class_library(cx) {
        return None;
    }
    match head_name(cx, n)? {
        "interface" => interface_typedef(cx, n),
        "class*" => class_typedef(cx, n),
        _ => None,
    }
}

fn interface_typedef<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    if head_shadowed(cx, "interface") {
        return None;
    }
    let parent = cx.parent()?;
    if head_name(cx, parent) != Some("define") {
        return None;
    }
    let children = code_children(parent);
    let [_, name_node, init] = children.as_slice() else {
        return None;
    };
    if name_node.kind() != "symbol" || init.id() != n.id() {
        return None;
    }
    let mut ancestors = cx.ancestors();
    if ancestors
        .next()
        .is_none_or(|first| first.id() != parent.id())
    {
        return None;
    }
    if !ancestors
        .take_while(|ancestor| ancestor.kind() != "program")
        .all(|ancestor| module_level_list(cx, ancestor))
    {
        return None;
    }
    let name = text(cx, *name_node);
    let exported = (!scope::bound(cx, "provide")
        && !scope::required_name(cx, "provide")
        && cx.is_exported(name))
        || local_interfaces(cx).binary_search(&ALL_DEFINED_OUT).is_ok();
    Some(TypeHead {
        def: Some(TypeDef {
            name,
            pos: pos_of(*name_node),
            visibility: if exported {
                Visibility::Exported
            } else {
                Visibility::Private
            },
            abstraction: true,
        }),
        impls: Vec::new(),
        container: None,
    })
}

fn class_typedef<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    if head_shadowed(cx, "class*") {
        return None;
    }
    let interfaces = code_child(n, 2).filter(|node| node.kind() == "list")?;
    let symbols = code_children(interfaces);
    if !symbols.iter().all(|symbol| symbol.kind() == "symbol") {
        return None;
    }
    let locals = local_interfaces(cx);
    let mut impls: Vec<ImplRef<'s>> = Vec::new();
    for symbol in symbols {
        let name = text(cx, symbol);
        if impls.iter().any(|impl_site| impl_site.name == name)
            || locals.binary_search(&name).is_err()
            || scope::required_name(cx, name)
            || enclosing_binds(cx, name, exempt_module_begin)
        {
            continue;
        }
        impls.push(ImplRef {
            name,
            pos: pos_of(symbol),
            is_generic: false,
            child_is_abstract: false,
        });
    }
    Some(TypeHead {
        def: None,
        impls,
        container: None,
    })
}

fn head_shadowed(cx: &Cx<'_, '_>, head: &str) -> bool {
    scope::required_name(cx, head)
        || enclosing_binds(cx, head, never_exempt)
        || scope::bound(cx, head)
}

fn enclosing_binds(
    cx: &Cx<'_, '_>,
    name: &str,
    is_exempt: fn(&Cx<'_, '_>, Node<'_>, &[Node<'_>]) -> bool,
) -> bool {
    let ancestors: Vec<Node<'_>> = cx.ancestors().collect();
    for (index, owner) in ancestors.iter().enumerate() {
        if owner.kind() != "list" {
            continue;
        }
        if is_exempt(cx, *owner, &ancestors[index + 1..]) {
            continue;
        }
        if scope::binds_in(cx, *owner, name) {
            return true;
        }
    }
    false
}

fn exempt_module_begin(cx: &Cx<'_, '_>, owner: Node<'_>, above: &[Node<'_>]) -> bool {
    head_name(cx, owner) == Some("begin")
        && above
            .iter()
            .take_while(|ancestor| ancestor.kind() != "program")
            .all(|ancestor| module_level_list(cx, *ancestor))
}

fn never_exempt(_cx: &Cx<'_, '_>, _owner: Node<'_>, _above: &[Node<'_>]) -> bool {
    false
}

fn local_interfaces<'c, 's>(cx: &'c Cx<'_, 's>) -> &'c [&'s str] {
    cx.file_names(FileSetKind::Member, || {
        let mut out = Vec::new();
        let Some(root) = cx.root() else {
            return out;
        };
        if scope::bound(cx, "interface") || scope::required_name(cx, "interface") {
            return out;
        }
        for form in module_forms(cx, root) {
            match head_name(cx, form) {
                Some("define") => {
                    let kids = code_children(form);
                    if let [_, name, init] = kids.as_slice()
                        && name.kind() == "symbol"
                        && head_name(cx, *init) == Some("interface")
                    {
                        out.push(text(cx, *name));
                    }
                }
                Some("provide")
                    if !scope::bound(cx, "provide")
                        && !scope::required_name(cx, "provide")
                        && !scope::bound(cx, "all-defined-out")
                        && mentions_all_defined_out(cx, form) =>
                {
                    out.push(ALL_DEFINED_OUT);
                }
                _ => {}
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    })
}

fn mentions_all_defined_out(cx: &Cx<'_, '_>, form: Node<'_>) -> bool {
    let mut pending = vec![form];
    while let Some(node) = pending.pop() {
        if node.kind() == "list" && head_name(cx, node) == Some("all-defined-out") {
            return true;
        }
        pending.extend(code_children(node));
    }
    false
}
