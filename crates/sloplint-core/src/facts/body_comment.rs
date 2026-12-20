use super::Pos;

/// A parser-recognized comment occupying its own line or lines, in source order.
/// `function` indexes `FileFacts::functions` for a body comment and is `None` at file scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyComment<'s> {
    pub pos: Pos,
    pub end_line: u32,
    pub text: &'s str,
    pub function: Option<u32>,
}
