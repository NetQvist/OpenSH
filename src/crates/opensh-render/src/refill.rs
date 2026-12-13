//! Refilling the renderer's owned copies of per-frame input in place: the `set_*` calls
//! copy each frame's input into the buffers of the previous frame's copy (no allocation
//! once they have grown to the scene's size).

/// Replaces `dst` with the entries of `src` that `keep` accepts.
pub(crate) fn copy_filtered<T: Copy>(dst: &mut Vec<T>, src: &[T], keep: impl FnMut(&&T) -> bool) {
    dst.clear();
    dst.extend(src.iter().filter(keep).copied());
}

/// `buf` emptied and refilled from `items` (an entry's own list, reused).
pub(crate) fn refilled<T>(mut buf: Vec<T>, items: impl IntoIterator<Item = T>) -> Vec<T> {
    buf.clear();
    buf.extend(items);
    buf
}

/// Replaces `dst` with one entry per item of `src`. `build` makes each entry from its
/// item and the buffer `spare` names in the entry it replaces (empty for a new entry), so
/// the entries' own lists keep their memory too.
pub(crate) fn rebuild<S, D, B: Default>(
    dst: &mut Vec<D>,
    src: impl IntoIterator<Item = S>,
    spare: impl Fn(&mut D) -> &mut B,
    mut build: impl FnMut(S, B) -> D,
) {
    let mut n = 0;
    for item in src {
        if let Some(old) = dst.get_mut(n) {
            let buf = std::mem::take(spare(old));
            *old = build(item, buf);
        } else {
            dst.push(build(item, B::default()));
        }
        n += 1;
    }
    dst.truncate(n);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebuild_reuses_inner_buffers() {
        let mut dst: Vec<(u32, Vec<u32>)> = vec![(0, Vec::with_capacity(64)), (1, Vec::new())];
        let ptr = dst[0].1.as_ptr();
        rebuild(
            &mut dst,
            [7u32],
            |d| &mut d.1,
            |x, buf| (x, refilled(buf, [x, x])),
        );
        assert_eq!(dst, vec![(7, vec![7, 7])]);
        assert_eq!(dst[0].1.as_ptr(), ptr);
        let mut flat = vec![1, 2, 3];
        copy_filtered(&mut flat, &[4, 5, 6], |x| **x != 5);
        assert_eq!(flat, vec![4, 6]);
    }
}
