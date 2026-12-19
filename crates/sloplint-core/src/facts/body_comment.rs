use super::Pos;

/// A comment that starts its own line inside a function body, in source
/// order. `function` indexes `FileFacts::functions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyComment<'s> {
    pub pos: Pos,
    pub end_line: u32,
    pub text: &'s str,
    pub function: u32,
}
