use sloplint_core::role::{CodeRole, RoleRegion};

use crate::hooks::narrow;

/// Columns here are tree-sitter's byte columns until
/// [`crate::walk::WalkState::push_region`] stores them as character columns.
pub(crate) fn region_of(n: tree_sitter::Node<'_>, role: CodeRole) -> RoleRegion {
    let start = n.start_position();
    let end = n.end_position();
    RoleRegion {
        start_line: narrow(start.row).saturating_add(1),
        start_column: narrow(start.column),
        end_line: narrow(end.row).saturating_add(1),
        end_column: narrow(end.column),
        role,
    }
}

pub(crate) fn attributed_region(
    item: tree_sitter::Node<'_>,
    leading: Option<tree_sitter::Node<'_>>,
    role: CodeRole,
) -> RoleRegion {
    let mut region = region_of(item, role);
    if let Some(node) = leading {
        let start = node.start_position().min(item.start_position());
        region.start_line = narrow(start.row).saturating_add(1);
        region.start_column = narrow(start.column);
    }
    region
}
