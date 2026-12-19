use tree_sitter::Node;

use super::WalkState;

impl WalkState<'_, '_, '_> {
    #[cfg(debug_assertions)]
    pub(super) fn open_node(&mut self, node: Node<'_>) {
        self.entered.push(node.id());
    }

    #[cfg(not(debug_assertions))]
    pub(super) fn open_node(&mut self, _node: Node<'_>) {}

    #[cfg(debug_assertions)]
    pub(super) fn close_node(&mut self, id: usize) {
        debug_assert_eq!(
            self.entered.pop(),
            Some(id),
            "nodes exit innermost first, so each node's marks sit on top of the stack"
        );
    }

    #[cfg(not(debug_assertions))]
    pub(super) fn close_node(&mut self, _id: usize) {}

    #[cfg(debug_assertions)]
    pub(crate) fn assert_mark_entered(&self, mark: usize) {
        debug_assert_eq!(
            self.entered.last(),
            Some(&mark),
            "a mark is keyed to the node being entered, or a later push would bury it"
        );
    }

    #[cfg(not(debug_assertions))]
    pub(crate) fn assert_mark_entered(&self, _mark: usize) {}
}
