use super::Pos;

/// The operation starting on the next line, with its exclusive byte end in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentTarget {
    Predicate(u32),
    Argument(u32),
    /// The parsed end of the expression the next line's operation evaluates,
    /// for languages whose statement can continue past the first line.
    Expression(u32),
}

/// A parser-recognized comment occupying its own line or lines, in source order.
/// `function` indexes `FileFacts::functions` for a body comment and is `None` at file scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyComment<'s> {
    pub pos: Pos,
    pub end_line: u32,
    pub text: &'s str,
    pub function: Option<u32>,
    pub target: Option<CommentTarget>,
}
