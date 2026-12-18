use std::collections::HashMap;

pub(crate) mod sealed {
    pub trait FromStreamPriv<T> {
        fn collect(&self);
    }
}

impl sealed::FromStreamPriv<()> for () {
    fn collect(&self) {}
}

impl<T: AsRef<str>> sealed::FromStreamPriv<T> for String {
    fn collect(&self) {}
}

impl<T> sealed::FromStreamPriv<T> for Vec<T> {
    fn collect(&self) {}
}

impl<K, V, S> sealed::FromStreamPriv<(K, V)> for HashMap<K, V, S> {
    fn collect(&self) {}
}

trait IntoItems<T> {
    fn count(&self) -> usize;
}

impl<T> IntoItems<T> for Vec<T> {
    fn count(&self) -> usize {
        self.len()
    }
}

impl<T> IntoItems<T> for Box<[T]> {
    fn count(&self) -> usize {
        self.len()
    }
}
