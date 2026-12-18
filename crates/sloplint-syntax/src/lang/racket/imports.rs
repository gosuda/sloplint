//! Racket `require` and `provide` extraction. Relative-string specs
//! resolve against the importing file, including `relative-in` anchors.
//! Collection specs, bare symbols and `(lib ...)` forms, name installed
//! libraries whose first collection is the external root, except the
//! core `racket` collection. An unfiltered spec opens every provided
//! name, `only-in` and `rename-in` bind the listed names, and `prefix-in`
//! or a filtering transformer binds a derived set.

use std::borrow::Cow;

use sloplint_core::facts::{Barrel, Import, ImportKind, ImportScope};
use tree_sitter::Node;

use crate::hooks::{Cx, last_segment, named_children, pos_of, strip_quotes, text};

use super::head::{Head, lookup_head};
use super::{code_child, code_children, define_name, flow, head_child, head_name};

/// Which names a spec binds. The outermost narrowing wrapper decides.
#[derive(Clone)]
enum Binds<'t> {
    All,
    Derived,
    Selected(Vec<Node<'t>>),
}

impl<'t> Binds<'t> {
    fn within(self, inner: Binds<'t>) -> Binds<'t> {
        match self {
            Binds::All => inner,
            outer => outer,
        }
    }
}

type Pending<'t> = Vec<(Node<'t>, String, Binds<'t>)>;

/// One required module: its path, the name tail, and the external root.
struct Library<'s> {
    module: Cow<'s, str>,
    name: &'s str,
    root: Option<&'s str>,
}

pub(super) fn push_require_spec<'s>(cx: &Cx<'_, 's>, spec: Node<'_>, out: &mut Vec<Import<'s>>) {
    let mut pending: Pending<'_> = vec![(spec, String::new(), Binds::All)];
    while let Some((spec, anchor, binds)) = pending.pop() {
        match spec.kind() {
            "string" => {
                let raw = strip_quotes(text(cx, spec));
                if raw.is_empty() || matches!(raw, "." | "..") {
                    continue;
                }
                let module = if anchor.is_empty() {
                    Cow::Borrowed(raw)
                } else {
                    Cow::Owned(rebase_relative(&anchor, raw))
                };
                if module.is_empty() {
                    continue;
                }
                let name = last_segment(raw, &["/"]);
                push_binds(
                    cx,
                    spec,
                    Library {
                        module,
                        name,
                        root: None,
                    },
                    &binds,
                    out,
                );
            }
            "symbol" => {
                if let Some(library) = collection(text(cx, spec)) {
                    push_binds(cx, spec, library, &binds, out);
                }
            }
            "list" => push_list_specs(cx, &anchor, binds, spec, &mut pending, out),
            _ => {}
        }
    }
}

/// Each queued node occupies a documented require-spec position. Transformer
/// expressions and unrecognized forms never contribute guessed dependencies.
fn push_list_specs<'s, 't>(
    cx: &Cx<'_, 's>,
    anchor: &str,
    binds: Binds<'t>,
    spec: Node<'t>,
    pending: &mut Pending<'t>,
    out: &mut Vec<Import<'s>>,
) {
    let kids = code_children(spec);
    let Some((head, operands)) = kids.split_first() else {
        return;
    };
    if head.kind() != "symbol" {
        return;
    }
    let (selected, binds) = match text(cx, *head) {
        "relative-in" => {
            push_relative_in(cx, anchor, &binds, operands, pending);
            return;
        }
        "lib" => {
            if let Some(library) = lib(cx, operands) {
                push_binds(cx, spec, library, &binds, out);
            }
            return;
        }
        "only-in" | "rename-in" => {
            let ids = operands.get(1..).unwrap_or_default().to_vec();
            (operands.get(..1), binds.within(Binds::Selected(ids)))
        }
        "except-in" | "subtract-in" | "submod" => (operands.get(..1), binds),
        "prefix-in" | "matching-identifiers-in" | "filtered-in" => {
            (operands.get(1..2), binds.within(Binds::Derived))
        }
        "for-meta" | "for-space" | "only-meta-in" | "only-space-in" => (operands.get(1..), binds),
        "combine-in" | "for-syntax" | "for-template" | "for-label" => (Some(operands), binds),
        "file" => {
            let relative = operands.first().is_some_and(|path| {
                let raw = strip_quotes(text(cx, *path));
                path.kind() == "string"
                    && !raw.starts_with(['/', '~'])
                    && !raw.contains(['\\', ':'])
            });
            (relative.then(|| &operands[..1]), binds)
        }
        _ => (None, binds),
    };
    if let Some(selected) = selected {
        pending.extend(
            selected
                .iter()
                .rev()
                .map(|&node| (node, anchor.to_owned(), binds.clone())),
        );
    }
}

/// `(relative-in base spec ...)` resolves each wrapped spec against the
/// base's directory instead of the importing file. The base is only the
/// resolution anchor, never an import. A base that is not a relative
/// string cannot be rebased, so the wrapped specs stay out instead of
/// resolving against the importing file.
fn push_relative_in<'t>(
    cx: &Cx<'_, '_>,
    outer: &str,
    binds: &Binds<'t>,
    kids: &[Node<'t>],
    pending: &mut Pending<'t>,
) {
    let Some((base, specs)) = kids.split_first() else {
        return;
    };
    if base.kind() != "string" {
        return;
    }
    let base = strip_quotes(text(cx, *base));
    if base.is_empty() || base.starts_with('/') || base.ends_with('/') {
        return;
    }
    let anchor = rebase_relative(outer, base);
    let dir = anchor.rsplit_once('/').map_or("", |(dir, _)| dir);
    pending.extend(
        specs
            .iter()
            .rev()
            .map(|&node| (node, dir.to_owned(), binds.clone())),
    );
}

/// Joins a `relative-in` anchor directory with a wrapped spec lexically:
/// `..` cancels only a preceding normal segment. Unresolved parents survive
/// until module-key resolution supplies the importing file's directory.
fn rebase_relative(dir: &str, spec: &str) -> String {
    let mut parts = Vec::new();
    for seg in dir.split('/').chain(spec.split('/')) {
        match seg {
            "" | "." => {}
            ".." if parts.last().is_some_and(|part| *part != "..") => {
                parts.pop();
            }
            _ => parts.push(seg),
        }
    }
    parts.join("/")
}

/// A collection-path segment: alphanumerics, `-`, `+` and `_`.
fn collection_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'+' | b'_'))
}

fn collection_path(path: &str) -> bool {
    path.split('/').all(collection_segment)
}

fn external_root(root: &str) -> Option<&str> {
    (root != "racket").then_some(root)
}

/// A bare collection symbol such as `net/url`; one segment names the
/// collection's `main.rkt`.
fn collection(path: &str) -> Option<Library<'_>> {
    let root = path.split('/').next()?;
    collection_path(path).then(|| Library {
        module: Cow::Borrowed(path),
        name: last_segment(path, &["/"]),
        root: external_root(root),
    })
}

/// `(lib "coll/file.rkt")`, `(lib "file.rkt" "coll" ...)` and `(lib "coll")`,
/// normalized to the collection path a bare symbol would name. A single
/// suffixed element names a file of the `mzlib` collection.
fn lib<'s>(cx: &Cx<'_, 's>, operands: &[Node<'_>]) -> Option<Library<'s>> {
    let parts = operands
        .iter()
        .map(|part| (part.kind() == "string").then(|| strip_quotes(text(cx, *part))))
        .collect::<Option<Vec<&'s str>>>()?;
    let (&file, dirs) = parts.split_first()?;
    let (file_dirs, leaf) = file.rsplit_once('/').unwrap_or(("", file));
    let (stem, suffixed) = match leaf.split_once('.') {
        Some((stem, "rkt" | "ss")) => (stem, true),
        Some(_) => return None,
        None => (leaf, false),
    };
    let valid = collection_segment(stem)
        && (file_dirs.is_empty() || collection_path(file_dirs))
        && dirs.iter().all(|dir| collection_path(dir));
    if !valid {
        return None;
    }
    let first = dirs
        .first()
        .copied()
        .or((!file_dirs.is_empty()).then_some(file_dirs))
        .map(|first| first.split('/').next().unwrap_or(first));
    let (module, root) = match first {
        Some(root) => {
            let mut segments = dirs.to_vec();
            if !file_dirs.is_empty() {
                segments.push(file_dirs);
            }
            segments.push(stem);
            (segments.join("/"), root)
        }
        None if suffixed => (format!("mzlib/{stem}"), "mzlib"),
        None => (stem.to_owned(), stem),
    };
    Some(Library {
        module: Cow::Owned(module),
        name: leaf,
        root: external_root(root),
    })
}

fn push_binds<'s>(
    cx: &Cx<'_, 's>,
    spec: Node<'_>,
    library: Library<'s>,
    binds: &Binds<'_>,
    out: &mut Vec<Import<'s>>,
) {
    let in_test = is_test_path(cx.path)
        || cx
            .ancestors()
            .any(|scope| flow::module_region(scope, cx).is_some());
    let import = Import {
        pos: pos_of(spec),
        module: library.module,
        name: library.name,
        alias: None,
        kind: ImportKind::Wildcard,
        scope: ImportScope::Module,
        in_test,
        is_reexport: false,
        external_root: library.root,
    };
    let ids = match binds {
        Binds::All => return out.push(import),
        Binds::Derived => {
            return out.push(Import {
                kind: ImportKind::Namespace,
                ..import
            });
        }
        Binds::Selected(ids) => ids,
    };
    let before = out.len();
    for &id in ids {
        if let Some((name, alias)) = selected_name(cx, id) {
            out.push(Import {
                pos: pos_of(id),
                name,
                alias,
                kind: ImportKind::Named,
                ..import.clone()
            });
        }
    }
    if out.len() == before {
        out.push(Import {
            kind: ImportKind::SideEffect,
            ..import
        });
    }
}

/// An `only-in` identifier, or an `[original bound]` pair.
fn selected_name<'s>(cx: &Cx<'_, 's>, id: Node<'_>) -> Option<(&'s str, Option<&'s str>)> {
    match id.kind() {
        "symbol" => Some((text(cx, id), None)),
        "list" => match code_children(id).as_slice() {
            [original, bound] if original.kind() == "symbol" && bound.kind() == "symbol" => {
                Some((text(cx, *original), Some(text(cx, *bound))))
            }
            _ => None,
        },
        _ => None,
    }
}

/// A Racket barrel is a file whose only code re-exports another module
/// (`(require "inner.rkt")` plus `(provide (all-from-out "inner.rkt"))`,
/// the `reprovide` pattern); any definition, submodule, or stray datum
/// means the file does more than forward.
pub(super) fn barrel(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<Barrel> {
    if root.kind() != "program" {
        return None;
    }
    let dir = cx.path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut targets = Vec::new();
    for child in named_children(root) {
        match child.kind() {
            "comment" | "block_comment" | "sexp_comment" | "extension" => {}
            "list" => {
                let mut kids = code_children(child).into_iter();
                let head = kids.next()?;
                if head.kind() != "symbol" {
                    return None;
                }
                match text(cx, head) {
                    "require" => {}
                    "provide" => {
                        for spec in kids {
                            collect_all_from_out(cx, dir, spec, &mut targets);
                        }
                    }
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
    if targets.is_empty() {
        None
    } else {
        Some(Barrel { targets })
    }
}

/// Bare symbols, `(lib ...)` collections and transformer wrappers never
/// resolve to a file, so only relative strings become barrel targets.
fn collect_all_from_out(
    cx: &Cx<'_, '_>,
    dir: &str,
    spec: Node<'_>,
    targets: &mut Vec<Vec<String>>,
) {
    if spec.kind() != "list" {
        return;
    }
    let mut kids = code_children(spec).into_iter();
    let Some(head) = kids.next() else {
        return;
    };
    if head.kind() != "symbol" || text(cx, head) != "all-from-out" {
        return;
    }
    for child in kids {
        if child.kind() != "string" {
            continue;
        }
        let raw = strip_quotes(text(cx, child));
        if raw.is_empty() || matches!(raw, "." | "..") {
            continue;
        }
        let joined = rebase_relative(dir, raw);
        if joined.is_empty() {
            continue;
        }
        targets.push(vec![joined]);
    }
}

fn is_test_path(path: &str) -> bool {
    let mut segments = path.split('/');
    let file = segments.next_back().unwrap_or(path);
    if file.rsplit_once('.').is_some_and(|(stem, extension)| {
        matches!(stem, "test" | "tests") && matches!(extension, "rkt" | "rktl" | "rktd")
    }) {
        return true;
    }
    segments.any(|segment| segment == "test" || segment == "tests")
}

/// Where a name leaves a provide frame: out of the file module, up to
/// the enclosing frame, or into the exclusions of an `except-out` frame.
#[derive(Clone, Copy)]
enum Up {
    Out,
    Within(usize),
    Excludes(usize),
}

struct Frame<'s> {
    up: Up,
    excluded: Vec<&'s str>,
}

/// Sends `name` up from `frame` unless a frame on the way excludes it.
fn deposit<'s>(frames: &mut [Frame<'s>], mut frame: usize, name: &'s str, out: &mut Vec<&'s str>) {
    loop {
        if frames[frame].excluded.contains(&name) {
            return;
        }
        match frames[frame].up {
            Up::Within(outer) => frame = outer,
            Up::Excludes(owner) => {
                frames[owner].excluded.push(name);
                return;
            }
            Up::Out => {
                out.push(name);
                return;
            }
        }
    }
}

/// The internal name a `contract-out` item exports: `[id contract]` or
/// `(rename internal external contract)`. A `struct` item exports
/// structure bindings, not a defined function.
fn contract_item_name<'s>(cx: &Cx<'_, 's>, item: Node<'_>) -> Option<&'s str> {
    if item.kind() != "list" {
        return None;
    }
    let name = match code_children(item).as_slice() {
        [head, internal, _, _] if text(cx, *head) == "rename" => *internal,
        [id, _] => *id,
        _ => return None,
    };
    (name.kind() == "symbol").then(|| text(cx, name))
}

/// Internal names that `provide` specs export from the file module, so
/// visibility resolves against the definition: `rename-out` and a
/// contract `rename` record the internal name, `prefix-out` renames only
/// external spellings, and `except-out` drops the bindings its later
/// specs name. `(all-defined-out)` expands to local definitions, including
/// interfaces. A keyword in `contract-out` consumes the next datum, a
/// type variable or submodule name. `provide/contract` is the legacy
/// shorthand for one `contract-out` spec. Struct, phase-shifted and
/// re-export specs export no function defined at module level.
///
/// Exclusions are pushed above their base, so every exclusion is
/// complete before the stack reaches the base it filters.
pub(super) fn provide_names<'s, 't>(
    cx: &Cx<'_, 's>,
    forms: &[Node<'_>],
    specs: &[Node<'t>],
    out: &mut Vec<&'s str>,
) {
    let mut frames = vec![Frame {
        up: Up::Out,
        excluded: Vec::new(),
    }];
    let mut pending: Vec<(Node<'t>, usize)> = specs.iter().map(|spec| (*spec, 0)).collect();
    while let Some((spec, frame)) = pending.pop() {
        if spec.kind() == "symbol" {
            deposit(&mut frames, frame, text(cx, spec), out);
            continue;
        }
        let Some(head) = head_name(cx, spec) else {
            continue;
        };
        let kids = code_children(spec);
        let operands = &kids[1..];
        match head {
            "all-defined-out" => {
                let defined = forms
                    .iter()
                    .filter(|form| {
                        head_name(cx, **form)
                            .is_some_and(|head| lookup_head(head) == Some(Head::Define))
                    })
                    .filter_map(|form| {
                        let name = code_child(*form, 1)?;
                        if name.kind() == "symbol" {
                            Some(text(cx, name))
                        } else {
                            define_name(cx, *form)
                        }
                    });
                for name in defined {
                    deposit(&mut frames, frame, name, out);
                }
            }
            "rename-out" => {
                let locals = operands
                    .iter()
                    .filter(|pair| pair.kind() == "list")
                    .filter_map(|pair| head_child(*pair))
                    .filter(|local| local.kind() == "symbol");
                for local in locals {
                    deposit(&mut frames, frame, text(cx, local), out);
                }
            }
            "contract-out" | "provide/contract" => {
                let mut items = operands.iter();
                while let Some(item) = items.next() {
                    if item.kind() == "keyword" {
                        items.next();
                    } else if let Some(name) = contract_item_name(cx, *item) {
                        deposit(&mut frames, frame, name, out);
                    }
                }
            }
            "combine-out" | "protect-out" => {
                pending.extend(operands.iter().map(|operand| (*operand, frame)));
            }
            "prefix-out" => pending.extend(operands.get(1).map(|operand| (*operand, frame))),
            "except-out" => {
                let Some((base, exclusions)) = operands.split_first() else {
                    continue;
                };
                let within = frames.len();
                frames.push(Frame {
                    up: Up::Within(frame),
                    excluded: Vec::new(),
                });
                pending.push((*base, within));
                for exclusion in exclusions {
                    pending.push((*exclusion, frames.len()));
                    frames.push(Frame {
                        up: Up::Excludes(within),
                        excluded: Vec::new(),
                    });
                }
            }
            _ => {}
        }
    }
}
