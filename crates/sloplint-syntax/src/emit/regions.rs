use sloplint_core::role::{CodeRole, RoleRegion};

use crate::hooks::narrow;

pub(crate) fn region_of(src: &str, n: tree_sitter::Node<'_>, role: CodeRole) -> RoleRegion {
    let start = n.start_position();
    let end = n.end_position();
    RoleRegion {
        start_line: narrow(start.row) + 1,
        start_column: column(src, start, n.start_byte()),
        end_line: narrow(end.row) + 1,
        end_column: column(src, end, n.end_byte()),
        role,
    }
}

pub(crate) fn attributed_region(
    src: &str,
    item: tree_sitter::Node<'_>,
    leading: Option<tree_sitter::Node<'_>>,
    role: CodeRole,
) -> RoleRegion {
    let mut start = (item.start_position(), item.start_byte());
    if let Some(extra) = leading {
        let at = (extra.start_position(), extra.start_byte());
        if (at.0.row, at.0.column) < (start.0.row, start.0.column) {
            start = at;
        }
    }
    let end = item.end_position();
    RoleRegion {
        start_line: narrow(start.0.row) + 1,
        start_column: column(src, start.0, start.1),
        end_line: narrow(end.row) + 1,
        end_column: column(src, end, item.end_byte()),
        role,
    }
}

/// Tree-sitter columns are byte offsets from the line start. Regions use the
/// one-based character columns that findings carry, so Unicode before an item
/// cannot move its finding into or out of the item's span.
fn column(src: &str, at: tree_sitter::Point, byte: usize) -> u32 {
    let start = byte.saturating_sub(at.column);
    let chars = match src.get(start..byte) {
        Some(prefix) if prefix.is_ascii() => at.column,
        Some(prefix) => prefix.chars().count(),
        None => at.column,
    };
    u32::try_from(chars.saturating_add(1)).unwrap_or(u32::MAX)
}
