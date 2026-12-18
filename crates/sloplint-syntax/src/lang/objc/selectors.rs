use std::collections::HashMap;
use std::ops::RangeInclusive;

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::calls::argument_value;
use crate::hooks::{child_by_field, count_named_child, find_named_child, has_child_kind, pos_of};

type Arity = RangeInclusive<usize>;
type Bindings<'s> = HashMap<&'s str, Arity>;

fn replace<'s>(bindings: &mut Bindings<'s>, name: &'s str, value: Option<Arity>) -> Option<Arity> {
    match value {
        Some(range) => bindings.insert(name, range),
        None => bindings.remove(name),
    }
}

fn intersect(left: Option<&Arity>, right: Option<&Arity>) -> Option<Arity> {
    let (left, right) = (left?, right?);
    let lo = *left.start().max(right.start());
    let hi = *left.end().min(right.end());
    (lo <= hi).then_some(lo..=hi)
}

#[derive(Default)]
struct Branch<'s> {
    end: usize,
    outer_journal: Option<usize>,
    active: bool,
    remaining: bool,
    arms: usize,
    initial: HashMap<&'s str, Option<Arity>>,
    outcomes: HashMap<&'s str, (usize, Option<Arity>)>,
}

impl<'s> Branch<'s> {
    fn select(&mut self, arm: Node<'_>, source: &str) {
        let condition = child_by_field(arm, "condition").map(|c| &source[c.byte_range()]);
        self.active = self.remaining && condition != Some("0");
        self.remaining &= arm.kind() != "preproc_else" && condition != Some("1");
    }

    fn close_arm(&mut self, bindings: &mut Bindings<'s>) {
        if !self.active {
            return;
        }
        self.arms += 1;
        for (name, original) in self.initial.drain() {
            let value = replace(bindings, name, original);
            self.outcomes
                .entry(name)
                .and_modify(|(count, common)| {
                    *count += 1;
                    *common = intersect(common.as_ref(), value.as_ref());
                })
                .or_insert((1, value));
        }
    }
}

#[derive(Default)]
struct Macros<'s> {
    bindings: Bindings<'s>,
    branches: Vec<Branch<'s>>,
}

impl<'s> Macros<'s> {
    fn active(&self) -> bool {
        self.branches.last().is_none_or(|branch| branch.active)
    }

    fn journal(&self) -> Option<usize> {
        let branch = self.branches.last()?;
        if branch.remaining || branch.arms != 0 {
            Some(self.branches.len() - 1)
        } else {
            branch.outer_journal
        }
    }

    fn assign(&mut self, name: &'s str, value: Option<Arity>) {
        if self.bindings.get(name) == value.as_ref() {
            return;
        }
        let previous = replace(&mut self.bindings, name, value);
        if let Some(index) = self.journal() {
            self.branches[index].initial.entry(name).or_insert(previous);
        }
    }

    fn join(&mut self, mut branch: Branch<'s>) {
        branch.close_arm(&mut self.bindings);
        let arms = branch.arms + usize::from(branch.remaining);
        for (name, (count, mut common)) in branch.outcomes {
            if count < arms {
                common = intersect(common.as_ref(), self.bindings.get(name));
            }
            self.assign(name, common);
        }
    }

    fn visit(&mut self, node: Node<'_>, source: &'s str) -> Option<Pos> {
        while let Some(branch) = self.branches.pop_if(|b| b.end <= node.start_byte()) {
            self.join(branch);
        }
        match node.kind() {
            "preproc_if" | "preproc_ifdef" => {
                let mut branch = Branch {
                    end: node.end_byte(),
                    outer_journal: self.journal(),
                    remaining: self.active(),
                    ..Branch::default()
                };
                branch.select(node, source);
                self.branches.push(branch);
            }
            "preproc_elif" | "preproc_elifdef" | "preproc_else" => {
                let branch = self.branches.last_mut()?;
                branch.close_arm(&mut self.bindings);
                branch.select(node, source);
            }
            _ if !self.active() => {}
            "argument_list" => return self.invalid_selector(node, source),
            "preproc_function_def" | "preproc_def" | "preproc_undef" | "preproc_call" => {
                self.directive(node, source);
            }
            _ => {}
        }
        None
    }

    fn directive(&mut self, node: Node<'_>, source: &'s str) {
        if node.kind() == "preproc_call" {
            if child_by_field(node, "directive")
                .is_some_and(|d| source[d.byte_range()].ends_with("undef"))
                && let Some(arg) = find_named_child(node, |c| c.kind() == "preproc_arg")
            {
                self.assign(source[arg.byte_range()].trim(), None);
            }
        } else if let Some(name) = child_by_field(node, "name") {
            self.assign(
                &source[name.byte_range()],
                child_by_field(node, "parameters").map(arity),
            );
        }
    }

    fn invalid_selector(&self, args: Node<'_>, source: &str) -> Option<Pos> {
        let selector = find_named_child(args, |part| part.kind() == "selector_argument")?;
        let allowed = args
            .parent()
            .and_then(|call| child_by_field(call, "function"))
            .and_then(|callee| self.bindings.get(&source[callee.byte_range()]));
        if allowed.is_some_and(|range| range.contains(&count_named_child(args, argument_value))) {
            None
        } else {
            Some(pos_of(selector))
        }
    }
}

fn arity(params: Node<'_>) -> Arity {
    if has_child_kind(params, "...") {
        let mut cursor = params.walk();
        let fixed = params
            .children(&mut cursor)
            .filter(|p| p.kind() == ",")
            .count();
        fixed..=usize::MAX
    } else {
        let fixed = count_named_child(params, |p| p.kind() == "identifier");
        fixed..=fixed
    }
}

pub(crate) fn error(root: Node<'_>, source: &str) -> Option<Pos> {
    if !source
        .split(':')
        .skip(1)
        .any(|s| s.trim_start().starts_with([',', ')', '/', '\\']))
    {
        return None;
    }
    let mut macros = Macros::default();
    let mut cursor = root.walk();
    loop {
        if let Some(pos) = macros.visit(cursor.node(), source) {
            return Some(pos);
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return None;
            }
        }
    }
}
