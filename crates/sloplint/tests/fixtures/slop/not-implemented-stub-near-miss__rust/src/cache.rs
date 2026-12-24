pub trait Source {
    fn name(&self) -> String {
        unimplemented!()
    }
}

pub enum Status {
    Unimplemented,
    Done,
}

pub fn load(entries: &[String], index: usize) -> Option<&String> {
    entries.get(index)
}

pub fn todo_items(items: &[String]) -> Vec<String> {
    items.to_vec()
}

pub fn is_pending(status: &Status) -> bool {
    matches!(status, Status::Unimplemented)
}

pub fn refuse(feature: &str) -> Result<(), String> {
    Err(format!("{feature} is not implemented"))
}

pub fn unimplemented_feature() -> ! {
    panic!("not implemented")
}
