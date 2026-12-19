use tree_sitter::Node;

use super::executable;
use crate::hooks::{Cx, first_named_child, first_named_child_matching, named_children, text};

fn error_type(ty: &str) -> bool {
    let last = ty.rsplit_once('.').map_or(ty, |(_, last)| last);
    last == "Error" || last.ends_with("_Error")
}

/// Odin's predeclared types that cannot hold an error; `any` can, so it is absent.
const BUILTIN_TYPES: &[&str] = &[
    "bool",
    "b8",
    "b16",
    "b32",
    "b64",
    "byte",
    "i8",
    "u8",
    "i16",
    "u16",
    "i32",
    "u32",
    "i64",
    "u64",
    "i128",
    "u128",
    "rune",
    "f16",
    "f32",
    "f64",
    "complex32",
    "complex64",
    "complex128",
    "quaternion64",
    "quaternion128",
    "quaternion256",
    "int",
    "uint",
    "uintptr",
    "rawptr",
    "string",
    "cstring",
    "typeid",
    "i16le",
    "u16le",
    "i32le",
    "u32le",
    "i64le",
    "u64le",
    "i128le",
    "u128le",
    "i16be",
    "u16be",
    "i32be",
    "u32be",
    "i64be",
    "u64be",
    "i128be",
    "u128be",
    "f16le",
    "f32le",
    "f64le",
    "f16be",
    "f32be",
    "f64be",
];

/// Whether a value of type `ty` holds an error: an error-named type does; a
/// builtin, pointer, array, map, procedure, or `Maybe` of a non-error does
/// not. Any other named type is unknown: only its declaration could tell.
pub(super) fn error_evidence(cx: &Cx<'_, '_>, mut ty: Node<'_>) -> Option<bool> {
    loop {
        if ty.kind() == "type" {
            ty = first_named_child(ty)?;
        }
        match ty.kind() {
            "identifier" | "field_type" if error_type(text(cx, ty)) => return Some(true),
            "identifier" => return BUILTIN_TYPES.contains(&text(cx, ty)).then_some(false),
            "pointer_type" | "array_type" | "map_type" | "procedure_type" => return Some(false),
            "polymorphic_type" => match named_children(ty).as_slice() {
                [base, value] if text(cx, *base) == "Maybe" => ty = *value,
                _ => return None,
            },
            _ => return None,
        }
    }
}

/// The annotation of `bound` in a `parameter` or `named_type` that declares it.
fn annotation<'a>(cx: &Cx<'_, '_>, decl: Node<'a>, bound: &str) -> Option<Node<'a>> {
    let mut named = false;
    let mut annotated = false;
    let mut cursor = decl.walk();
    for child in decl.children(&mut cursor) {
        if !child.is_named() {
            annotated |= text(cx, child) == ":";
        } else if annotated {
            return named.then_some(child);
        } else {
            named |= child.kind() == "identifier" && text(cx, child) == bound;
        }
    }
    None
}

/// The effective `named_type` for `elements[index]`: a bare name in a mixed
/// result tuple shares the next named result, `(err, other: os.Error)`; a
/// bare type shares nothing on its own.
fn effective_named_type<'a>(elements: &[Node<'a>], index: usize) -> Option<Node<'a>> {
    let (element, later) = elements.get(index..)?.split_first()?;
    let shared = element.kind() == "type"
        && first_named_child(*element).is_some_and(|name| name.kind() == "identifier");
    let named = if shared {
        later.iter().find(|next| next.kind() != "type")?
    } else {
        element
    };
    (named.kind() == "named_type").then_some(*named)
}

fn tuple_annotation<'t>(cx: &Cx<'_, '_>, tuple: Node<'t>, bound: &str) -> Option<Node<'t>> {
    let elements: Vec<_> = named_children(tuple)
        .into_iter()
        .filter(|e| executable(*e))
        .collect();
    elements
        .iter()
        .enumerate()
        .find_map(|(index, &element)| match element.kind() {
            "named_type" => annotation(cx, element, bound),
            "type" if text(cx, element) == bound => {
                let named = effective_named_type(&elements, index)?;
                first_named_child_matching(named, &["type"])
            }
            _ => None,
        })
}

/// The annotation of `bound` as a parameter or named result of the enclosing
/// procedure, and whether it is a result. Odin procedures capture nothing, so
/// only the innermost procedure can declare it.
pub(super) fn signature_annotation<'t>(cx: &Cx<'t, '_>, bound: &str) -> Option<(Node<'t>, bool)> {
    let procedure = cx.ancestors().find(|node| node.kind() == "procedure")?;
    named_children(procedure)
        .into_iter()
        .find_map(|part| match part.kind() {
            "parameters" => named_children(part)
                .into_iter()
                .filter(|param| param.kind() == "parameter")
                .find_map(|param| annotation(cx, param, bound))
                .map(|ty| (ty, false)),
            "named_type" => annotation(cx, part, bound).map(|ty| (ty, true)),
            "type" => first_named_child_matching(part, &["tuple_type"])
                .and_then(|tuple| tuple_annotation(cx, tuple, bound))
                .map(|ty| (ty, true)),
            _ => None,
        })
}

/// The declared type of result `index`. In a named result list a bare name
/// shares the type of the next named result: `(lower, upper: ^f64)`.
pub(super) fn result_type(results: Node<'_>, index: usize) -> Option<Node<'_>> {
    let elements: Vec<Node<'_>> = match first_named_child(results) {
        Some(tuple) if results.kind() == "type" && tuple.kind() == "tuple_type" => {
            named_children(tuple)
                .into_iter()
                .filter(|e| executable(*e))
                .collect()
        }
        _ => vec![results],
    };
    if elements.iter().all(|element| element.kind() == "type") {
        return elements.get(index).copied();
    }
    let named = effective_named_type(&elements, index)?;
    first_named_child_matching(named, &["type"])
}
