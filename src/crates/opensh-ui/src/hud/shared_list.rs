//! [`SharedList`]: a list the game keeps between frames and hands to every frame's
//! [`HudModel`](super::HudModel) by pointer (the message log, the captain's log, the
//! radio messages). Each change takes a new revision, so the HUD lays a list's text out
//! again only when its revision changed.

use std::ops::Deref;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The next revision; process-wide, so two lists never share a revision unless one is a
/// copy of the other (0 is the empty default).
static NEXT_REVISION: AtomicU64 = AtomicU64::new(1);

fn next_revision() -> u64 {
    NEXT_REVISION.fetch_add(1, Ordering::Relaxed)
}

/// A list shared by reference count: cloning it copies a pointer. Changing it
/// ([`SharedList::push`], [`SharedList::edit`]) copies the items only while an earlier
/// model still holds them, and gives the list a new [`SharedList::revision`].
#[derive(Debug, Clone)]
pub struct SharedList<T> {
    revision: u64,
    items: Arc<Vec<T>>,
}

impl<T> Default for SharedList<T> {
    fn default() -> Self {
        Self {
            revision: 0,
            items: Arc::new(Vec::new()),
        }
    }
}

impl<T> SharedList<T> {
    /// The revision: equal revisions mean equal items.
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

impl<T: Clone> SharedList<T> {
    /// Adds an item at the end.
    pub fn push(&mut self, item: T) {
        self.edit().push(item);
    }

    /// The items to change (the list takes a new revision).
    pub fn edit(&mut self) -> &mut Vec<T> {
        self.revision = next_revision();
        Arc::make_mut(&mut self.items)
    }
}

impl<T> Deref for SharedList<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.items
    }
}

impl<T> From<Vec<T>> for SharedList<T> {
    fn from(items: Vec<T>) -> Self {
        Self {
            revision: next_revision(),
            items: Arc::new(items),
        }
    }
}

impl<T> FromIterator<T> for SharedList<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self::from(iter.into_iter().collect::<Vec<T>>())
    }
}

/// Equal items (the revisions are not compared).
impl<T: PartialEq> PartialEq for SharedList<T> {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_take_new_revisions_and_copies_share() {
        let mut a: SharedList<u32> = vec![1, 2].into();
        let b = a.clone();
        assert_eq!(a.revision(), b.revision());
        a.push(3);
        assert_ne!(a.revision(), b.revision());
        assert_eq!(
            (&*a, &*b),
            (&[1, 2, 3][..], &[1, 2][..]),
            "the copy kept its items"
        );
        let c: SharedList<u32> = [1, 2].into_iter().collect();
        assert_eq!(c, b);
        assert_ne!(c.revision(), b.revision());
        assert_eq!(SharedList::<u32>::default().revision(), 0);
    }
}
