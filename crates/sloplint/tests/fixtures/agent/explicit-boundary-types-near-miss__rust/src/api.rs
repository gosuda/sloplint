//! Rust signatures are always fully typed, so the rule never fires here.

pub fn parse(input: &str) -> Result<u32, ParseError> {
    input.parse().map_err(|_| ParseError)
}

pub struct ParseError;

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("parse error")
    }
}

pub trait Reload {
    fn reload(&self, reason: &str) -> bool;
}

pub struct Cached;

impl Reload for Cached {
    fn reload(&self, _reason: &str) -> bool {
        false
    }
}

pub fn inference_only() {
    let count = 3;
    let closure = |value: u32| value + count;
    let _ = closure(1);
}
