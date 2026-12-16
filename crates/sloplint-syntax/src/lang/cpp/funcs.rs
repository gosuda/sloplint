//! Cpp function heads, visibility, and return types.

mod namespaces;

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use tree_sitter::Node;

use crate::hooks::{
    Cx, child_by_field, first_named_child_matching, has_child_kind, named_children, text, trimmed,
};
use crate::lang::c_family::{self, inner, span};
pub(crate) use namespaces::{ScopeMembers, qualified_function};
pub(super) use namespaces::{function_bindings, hides_global_name, std_directive_visible};

pub(crate) fn member_list<'t>(cx: &Cx<'t, '_>, n: Node<'_>) -> Option<Node<'t>> {
    let parent = cx.parent_of(n)?;
    if parent.kind() == "field_declaration_list" {
        return Some(parent);
    }
    if parent.kind() == "template_declaration" {
        return cx
            .parent_of(parent)
            .filter(|g| g.kind() == "field_declaration_list");
    }
    None
}

pub(crate) fn is_public<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    fd: Node<'_>,
    list: Option<Node<'_>>,
    slot: Option<ScopeMember>,
) -> bool {
    if in_anonymous(cx) {
        return false;
    }
    if let Some(found) = slot {
        return found.public;
    }
    let Some(items) = list else {
        return !c_family::has_static(cx, n) && !namespaces::declared_static(cx, fd);
    };
    let anchor = cx
        .parent()
        .filter(|p| p.kind() == "template_declaration")
        .unwrap_or(n);
    cx.members
        .state_before(items, anchor, |sib| access_marker(cx, sib))
        .unwrap_or_else(|| cx.parent_of(items).is_some_and(head_is_struct))
}

pub(crate) fn access_marker(cx: &Cx<'_, '_>, sib: Node<'_>) -> Option<bool> {
    if sib.kind() == "access_specifier" {
        let label = trimmed(cx, sib);
        return Some(label.starts_with("public") || label.starts_with("protected"));
    }
    // Qt resets access to private; legacy Unreal class/interface macros reset
    // it to public. GENERATED_BODY and its USTRUCT alias preserve access.
    if sib.kind() == "macro_declaration" {
        return match sib.child(0).map(|name| name.kind()) {
            Some("Q_OBJECT") | Some("Q_GADGET") => Some(false),
            Some("GENERATED_UCLASS_BODY")
            | Some("GENERATED_UINTERFACE_BODY")
            | Some("GENERATED_IINTERFACE_BODY") => Some(true),
            _ => None,
        };
    }
    None
}

pub(crate) fn in_anonymous(cx: &Cx<'_, '_>) -> bool {
    cx.ancestors().any(|found| {
        found.kind() == "namespace_definition" && child_by_field(found, "name").is_none()
    })
}

/// First `preproc_*_in_guarded_class` arm of a `guarded_class` node. `#else`
/// and `#elif` arms nest inside it as `alternative` children.
fn guarded_arm(n: Node<'_>) -> Option<Node<'_>> {
    named_children(n)
        .into_iter()
        .find(|c| c.kind().ends_with("_in_guarded_class"))
}

/// Class name for both specifier kinds and `guarded_class`: the arm carries the
/// directive's own `name` field (the `#ifdef` macro) before the class name, so
/// the last `name` field of the arm is the class.
pub(crate) fn class_name_node<'t>(class: Node<'t>) -> Option<Node<'t>> {
    if class.kind() != "guarded_class" {
        return child_by_field(class, "name");
    }
    let arm = guarded_arm(class)?;
    let mut cursor = arm.walk();
    arm.children_by_field_name("name", &mut cursor).last()
}

/// Class body: the `body` field on specifiers, the shared
/// `field_declaration_list` child on `guarded_class`.
pub(crate) fn class_body<'t>(class: Node<'t>) -> Option<Node<'t>> {
    child_by_field(class, "body").or_else(|| {
        (class.kind() == "guarded_class")
            .then(|| {
                named_children(class)
                    .into_iter()
                    .find(|c| c.kind() == "field_declaration_list")
            })
            .flatten()
    })
}

/// Members default public under `struct`/`union` — for `guarded_class` the
/// keyword is an anonymous token inside the head arm.
pub(crate) fn head_is_struct(class: Node<'_>) -> bool {
    match class.kind() {
        "struct_specifier" | "union_specifier" => true,
        "guarded_class" => guarded_arm(class).is_some_and(|arm| {
            let mut cursor = arm.walk();
            arm.children(&mut cursor)
                .any(|c| c.kind() == "struct" || c.kind() == "union")
        }),
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScopeMember {
    pub(crate) forced: bool,
    pub(crate) public: bool,
}

/// One member declaration under a name, keyed by its parameter signature so
/// an out-of-class definition finds the overload it defines.
#[derive(Clone, Copy)]
pub(crate) struct Overload {
    signature: u64,
    member: ScopeMember,
}

type ClassMembers<'s> = HashMap<&'s str, Vec<Overload>>;

pub(super) fn member_key<'s>(cx: &Cx<'_, 's>, name: Node<'_>) -> &'s str {
    if name.kind() == "operator_cast_name" {
        "operator"
    } else {
        text(cx, name)
    }
}

fn class_members<'s>(
    cx: &Cx<'_, 's>,
    class: Node<'_>,
    body: Node<'_>,
    anonymous: bool,
) -> (ClassMembers<'s>, ClassMembers<'s>) {
    let mut fields = ClassMembers::new();
    let mut templates = ClassMembers::new();
    let fallback = head_is_struct(class);
    let mut items = body.walk();
    for anchor in body.named_children(&mut items) {
        let (decl, members) = match anchor.kind() {
            "field_declaration" => (anchor, &mut fields),
            "declaration"
                if child_by_field(anchor, "declarator")
                    .is_some_and(|d| d.kind() == "operator_cast") =>
            {
                (anchor, &mut fields)
            }
            "template_declaration" => {
                let Some(decl) = first_named_child_matching(anchor, &["declaration"]) else {
                    continue;
                };
                (decl, &mut templates)
            }
            _ => continue,
        };
        let public = !anonymous
            && cx
                .members
                .state_before(body, anchor, |sib| access_marker(cx, sib))
                .unwrap_or(fallback);
        let field = anchor.kind() == "field_declaration";
        let virtual_keyword = field && has_child_kind(decl, "virtual");
        let mut cursor = decl.walk();
        for outer in decl.children_by_field_name("declarator", &mut cursor) {
            let Some((name, function)) = declarator_parts(outer) else {
                continue;
            };
            let forced = virtual_keyword
                || field && function.is_some_and(|fd| has_child_kind(fd, "virtual_specifier"));
            members
                .entry(member_key(cx, name))
                .or_default()
                .push(Overload {
                    signature: function.map_or(0, |fd| signature(cx, fd)),
                    member: ScopeMember { forced, public },
                });
        }
    }
    (fields, templates)
}

pub(super) fn declarator_parts(mut node: Node<'_>) -> Option<(Node<'_>, Option<Node<'_>>)> {
    let mut function = None;
    loop {
        match node.kind() {
            "identifier" | "field_identifier" | "destructor_name" | "operator_name" => {
                return Some((node, function));
            }
            "operator_cast" => return Some((child_by_field(node, "declarator")?, Some(node))),
            "qualified_identifier" | "template_function" | "template_method" => {
                let name = child_by_field(node, "name")?;
                if function.is_none()
                    && matches!(name.kind(), "qualified_identifier" | "operator_cast")
                {
                    node = name;
                    continue;
                }
                return Some((name, function));
            }
            "function_declarator" => function = Some(node),
            "parenthesized_declarator" | "attributed_declarator" => {}
            "pointer_declarator" | "reference_declarator" | "array_declarator" => function = None,
            _ => return None,
        }
        node = inner(node)?;
    }
}

/// The declaration an out-of-class definition `fd` defines: the overload with
/// its parameter signature, else the reading every overload shares, else the
/// most restrictive one, so an unmatched definition never reads as public.
pub(crate) fn overload_member(
    cx: &Cx<'_, '_>,
    overloads: &[Overload],
    fd: Node<'_>,
) -> Option<ScopeMember> {
    let shared = merged(overloads)?;
    if overloads.iter().all(|overload| overload.member == shared) {
        return Some(shared);
    }
    let signature = signature(cx, fd);
    Some(
        overloads
            .iter()
            .find(|overload| overload.signature == signature)
            .map_or(shared, |overload| overload.member),
    )
}

fn merged(overloads: &[Overload]) -> Option<ScopeMember> {
    overloads
        .iter()
        .map(|overload| overload.member)
        .reduce(|left, right| ScopeMember {
            forced: left.forced || right.forced,
            public: left.public && right.public,
        })
}

/// Hash of a function declarator's parameter types and cv/ref qualifiers.
/// Parameter names, default arguments, and comments are left out, so a member
/// declaration and its out-of-class definition hash alike.
fn signature(cx: &Cx<'_, '_>, fd: Node<'_>) -> u64 {
    let mut hasher = DefaultHasher::new();
    for part in named_children(fd) {
        match part.kind() {
            "parameter_list" => {
                let mut cursor = part.walk();
                for item in part.children(&mut cursor) {
                    if item.kind().ends_with("parameter_declaration") {
                        hash_parameter(cx, item, &mut hasher);
                    } else {
                        hash_tokens(cx, item, false, &mut hasher);
                    }
                }
            }
            "type_qualifier" | "ref_qualifier" => hash_tokens(cx, part, false, &mut hasher),
            "operator_cast_name" => hash_conversion(cx, part, &mut hasher),
            _ => {}
        }
    }
    hasher.finish()
}

fn hash_conversion(cx: &Cx<'_, '_>, name: Node<'_>, state: &mut DefaultHasher) {
    let mut qualifiers = (false, false);
    let mut absorb = |part: Node<'_>| match (part.kind(), text(cx, part)) {
        ("type_qualifier", "const") => qualifiers.0 = true,
        ("type_qualifier", "volatile") => qualifiers.1 = true,
        _ => hash_tokens(cx, part, false, state),
    };
    let mut cursor = name.walk();
    for child in name.children(&mut cursor) {
        if child.kind() == "sized_type_specifier" {
            let mut words = child.walk();
            child.children(&mut words).for_each(&mut absorb);
        } else {
            absorb(child);
        }
    }
    qualifiers.hash(state);
}

/// Tokens of one parameter before its `=` default, without its declared name
/// or the top-level `const`/`volatile` of a by-value parameter, which the
/// function type drops: `f(const int)` and `f(int)` declare one function.
fn hash_parameter(cx: &Cx<'_, '_>, param: Node<'_>, hasher: &mut DefaultHasher) {
    let by_value = child_by_field(param, "declarator").is_none_or(|d| d.kind() == "identifier");
    let mut cursor = param.walk();
    let mut more = cursor.goto_first_child();
    while more && cursor.node().kind() != "=" {
        let node = cursor.node();
        let top_level_cv = by_value && node.kind() == "type_qualifier";
        if !top_level_cv {
            let in_declarator = cursor.field_name() == Some("declarator");
            hash_tokens(cx, node, in_declarator, hasher);
        }
        more = cursor.goto_next_sibling();
    }
}

fn hash_tokens(cx: &Cx<'_, '_>, node: Node<'_>, in_declarator: bool, hasher: &mut DefaultHasher) {
    if node.is_extra() || (in_declarator && node.kind() == "identifier") {
        return;
    }
    if node.child_count() == 0 {
        text(cx, node).hash(hasher);
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        hash_tokens(cx, child, in_declarator, hasher);
    }
}

pub(crate) fn is_bound(n: Node<'_>, fd: Node<'_>) -> bool {
    has_child_kind(fd, "virtual_specifier") || has_child_kind(n, "virtual")
}

pub(crate) struct QualifiedFunction<'t, 's> {
    pub(crate) name: Node<'t>,
    pub(crate) class: Option<&'t ClassMembers<'s>>,
}

pub(crate) fn return_type<'s>(cx: &Cx<'_, 's>, n: Node<'_>, fd: Node<'_>) -> Option<&'s str> {
    if fd.kind() == "operator_cast" {
        let name = child_by_field(fd, "declarator")?;
        return text(cx, name).strip_prefix("operator").map(str::trim_start);
    }
    if let Some(trailing) = child_by_field(n, "trailing_return_type") {
        return child_by_field(trailing, "type_descriptor").map(|t| text(cx, t));
    }
    let ty = child_by_field(n, "type")?;
    Some(span(cx, ty, fd))
}

#[cfg(test)]
mod tests {
    use super::namespaces::scope_member;
    use crate::hooks::{
        ChainRoots, Cx, FileNameSets, MemberStates, child_by_field, named_children,
    };
    use sloplint_core::lang::Lang;

    fn with_cx<R>(src: &str, f: impl FnOnce(&Cx<'_, '_>) -> R) -> R {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_cpp::LANGUAGE.into())
            .expect("load cpp grammar");
        let tree = parser.parse(src, None).expect("parse cpp");
        let members = MemberStates::default();
        let chains = ChainRoots::default();
        let names = FileNameSets::default();
        let levels = vec![vec![tree.root_node()]];
        let file_cx = Cx::file(src, "a.cc", Lang::Cpp, &members, &chains, &names);
        let cx = file_cx.scoped(&[], &[], &levels);
        f(&cx)
    }

    #[test]
    fn scope_member_reads_each_declared_name() {
        let src = "class Widget {\n public:\n  void run();\n  void run(int);\n private:\n  int hidden;\n};\nvoid Widget::run() {}\n";
        with_cx(src, |cx| {
            let seen = |scope: &str, name: &str| {
                scope_member(cx, scope, name).map(|m| (m.forced, m.public))
            };
            assert_eq!(seen("Widget", "run"), Some((false, true)));
            assert_eq!(seen("Widget", "hidden"), Some((false, false)));
            assert_eq!(seen("Widget", "missing"), None);
            assert_eq!(seen("Gadget", "run"), None);
        });
    }

    #[test]
    fn scope_member_marks_virtual_and_struct_default_access() {
        let src = "class Base {\n public:\n  virtual void tick();\n};\nstruct Plain {\n  void go();\n};\nclass Sealed {\n  void go();\n};\n";
        with_cx(src, |cx| {
            let seen = |scope: &str, name: &str| {
                scope_member(cx, scope, name).map(|m| (m.forced, m.public))
            };
            assert_eq!(seen("Base", "tick"), Some((true, true)));
            assert_eq!(seen("Plain", "go"), Some((false, true)));
            assert_eq!(seen("Sealed", "go"), Some((false, false)));
        });
    }

    #[test]
    fn scope_member_sees_every_declarator_of_a_field() {
        let src = "struct Pair {
            int left = []{ struct Tag final {}; return 0; }(), right;
        };";
        with_cx(src, |cx| {
            let seen = |scope: &str, name: &str| {
                scope_member(cx, scope, name).map(|m| (m.forced, m.public))
            };
            assert_eq!(seen("Pair", "left"), Some((false, true)));
            assert_eq!(seen("Pair", "right"), Some((false, true)));
        });
    }

    #[test]
    fn out_of_class_definitions_read_their_own_overload() {
        let src = "class Mixer {\n public:\n  void tune(int level);\n  virtual void tune(char);\n  void tune(float level);\n private:\n  void tune(double ratio = 1.0);\n  void tune(long);\n};\nvoid Mixer::tune(int) {}\nvoid Mixer::tune(char) {}\nvoid Mixer::tune(double) {}\nvoid Mixer::tune(long int) {}\nvoid Mixer::tune(const float) {}\n";
        with_cx(src, |cx| {
            let root = cx.root().expect("parsed root");
            let seen: Vec<_> = named_children(root)
                .into_iter()
                .filter(|node| node.kind() == "function_definition")
                .map(|definition| {
                    let outer = child_by_field(definition, "declarator").expect("declarator");
                    let (_, fd) = super::declarator_parts(outer).expect("declarator parts");
                    let fd = fd.expect("function declarator");
                    let found = super::qualified_function(cx, fd).expect("qualified definition");
                    let overloads = found.class.and_then(|class| class.get("tune"));
                    overloads
                        .and_then(|overloads| super::overload_member(cx, overloads, fd))
                        .map(|m| (m.forced, m.public))
                })
                .collect();
            assert_eq!(
                seen,
                [
                    Some((false, true)),
                    Some((true, true)),
                    Some((false, false)),
                    Some((true, false)),
                    Some((false, true)),
                ]
            );
        });
    }
}
