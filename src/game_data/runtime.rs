//! Compatibility views of the currently selected installation.
//!
//! Each view owns an Arc guard. Publishing a new game releases the previous
//! snapshot as soon as the last reader drops it. Only distinct schema symbols
//! are interned for the older string-based APIs.

use std::collections::HashSet;
use std::ops::Deref;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use super::metadata::Metadata;

pub fn intern(value: impl AsRef<str>) -> &'static str {
    static STRINGS: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut strings = STRINGS.get_or_init(Default::default).lock().unwrap();
    if let Some(value) = strings.get(value.as_ref()) {
        return value;
    }
    let value = Box::leak(value.as_ref().to_owned().into_boxed_str());
    strings.insert(value);
    value
}

fn current() -> &'static RwLock<Arc<Metadata>> {
    static CURRENT: OnceLock<RwLock<Arc<Metadata>>> = OnceLock::new();
    CURRENT.get_or_init(Default::default)
}
pub fn metadata() -> Arc<Metadata> {
    #[cfg(test)]
    if let Some(snapshot) = TEST_METADATA.with(|current| current.borrow().clone()) {
        return snapshot;
    }
    current().read().unwrap().clone()
}
#[cfg(test)]
thread_local! {
    static TEST_METADATA:std::cell::RefCell<Option<Arc<Metadata>>>=const{std::cell::RefCell::new(None)};
}
#[cfg(test)]
pub(crate) fn scoped_for_test(snapshot: impl Into<Arc<Metadata>>) -> TestMetadata {
    TestMetadata(TEST_METADATA.with(|cur| cur.replace(Some(snapshot.into()))))
}
#[cfg(test)]
pub(crate) struct TestMetadata(Option<Arc<Metadata>>);
#[cfg(test)]
impl Drop for TestMetadata {
    fn drop(&mut self) {
        TEST_METADATA.with(|cur| cur.replace(self.0.take()));
    }
}
pub(crate) fn install(metadata: Arc<Metadata>) {
    *current().write().unwrap() = metadata;
}
pub fn clear() {
    install(Arc::default());
}

/// A lightweight selector. Resolve it once to borrow several entries.
pub struct RuntimeSlice<T: 'static>(pub fn(&Metadata) -> &[T]);
impl<T> Copy for RuntimeSlice<T> {}
impl<T> Clone for RuntimeSlice<T> {
    fn clone(&self) -> Self {
        *self
    }
}
pub struct Snapshot<T: 'static>(Arc<Metadata>, RuntimeSlice<T>);
impl<T> Deref for Snapshot<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        (self.1.0)(&self.0)
    }
}
impl<T: Clone> RuntimeSlice<T> {
    pub fn snapshot(self) -> Snapshot<T> {
        Snapshot(metadata(), self)
    }
    pub fn len(self) -> usize {
        self.snapshot().len()
    }
    pub fn is_empty(self) -> bool {
        self.snapshot().is_empty()
    }
    pub fn get(self, index: usize) -> Option<T> {
        self.snapshot().get(index).cloned()
    }
    pub fn first(self) -> Option<T> {
        self.get(0)
    }
    pub fn iter(self) -> Entries<T> {
        let view = self.snapshot();
        Entries {
            indices: 0..view.len(),
            view,
        }
    }
}
pub struct Entries<T: 'static> {
    view: Snapshot<T>,
    indices: std::ops::Range<usize>,
}
impl<T: Clone> Iterator for Entries<T> {
    type Item = T;
    fn next(&mut self) -> Option<T> {
        self.indices.next().map(|i| self.view[i].clone())
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.indices.size_hint()
    }
}
impl<T: Clone> ExactSizeIterator for Entries<T> {}
impl<T: Clone> IntoIterator for RuntimeSlice<T> {
    type Item = T;
    type IntoIter = Entries<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl<T: Clone> IntoIterator for &RuntimeSlice<T> {
    type Item = T;
    type IntoIter = Entries<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_views_stay_consistent_then_release_their_snapshot() {
        let guard = scoped_for_test(Metadata {
            layers: vec!["old"],
            ..Default::default()
        });
        let old = Arc::downgrade(&metadata());
        let view = crate::schema::LAYERS.snapshot();
        drop(guard);
        assert_eq!(&*view, &["old"]);
        drop(view);
        assert!(old.upgrade().is_none());
    }
}
