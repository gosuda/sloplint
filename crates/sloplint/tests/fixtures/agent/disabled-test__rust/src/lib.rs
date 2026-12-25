pub fn find(id: &str) -> Option<&str> {
    let id = id.trim();
    (!id.is_empty()).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::find;

    #[test]
    #[ignore]
    fn keeps_the_id() {
        assert_eq!(find("a"), Some("a"));
    }
}
