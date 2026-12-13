//! Finding a byte string in a file's bytes (a name in a library file before parsing it).
//!
//! The scan skips 64-byte blocks without the needle's first byte (the standard library's
//! byte test on a block is vectorised), so a scan over a data set's libraries (hundreds of
//! megabytes) takes a fraction of a second where a compare at every offset took seconds.

/// Bytes tested at once for the needle's first byte.
const BLOCK: usize = 64;

/// The first offset of `needle` in `hay` (`None` for an empty needle).
pub fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    find_by(hay, needle, |a, b| a == b)
}

/// Whether `hay` contains `needle`.
pub fn contains(hay: &[u8], needle: &[u8]) -> bool {
    find(hay, needle).is_some()
}

/// Whether `hay` contains `needle`, ASCII letters in either case.
pub fn contains_ignore_case(hay: &[u8], needle: &[u8]) -> bool {
    find_by(hay, needle, |a, b| a.eq_ignore_ascii_case(b)).is_some()
}

fn find_by(hay: &[u8], needle: &[u8], same: impl Fn(&[u8], &[u8]) -> bool) -> Option<usize> {
    let (&first, _) = needle.split_first()?;
    if needle.len() > hay.len() {
        return None;
    }
    let (lower, upper) = (first.to_ascii_lowercase(), first.to_ascii_uppercase());
    let either_case = same(&[lower], &[upper]) && lower != upper;
    let last_start = hay.len() - needle.len();
    let mut at = 0;
    while at <= last_start {
        let block = &hay[at..hay.len().min(at + BLOCK)];
        let hit = if either_case {
            block.contains(&lower) || block.contains(&upper)
        } else {
            block.contains(&first)
        };
        if hit {
            for (k, &b) in block.iter().enumerate() {
                let start = at + k;
                if start > last_start {
                    return None;
                }
                let candidate = if either_case {
                    b == lower || b == upper
                } else {
                    b == first
                };
                if candidate && same(&hay[start..start + needle.len()], needle) {
                    return Some(start);
                }
            }
        }
        at += block.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_across_blocks_and_at_the_ends() {
        let mut hay = vec![b'x'; 200];
        hay[62..68].copy_from_slice(b"Cannon");
        assert_eq!(find(&hay, b"Cannon"), Some(62));
        assert_eq!(find(&hay, b"cannon"), None);
        assert!(contains_ignore_case(&hay, b"CANNON"));
        hay[194..].copy_from_slice(b"FuMB37");
        assert!(contains(&hay, b"FuMB37"));
        assert!(contains_ignore_case(&hay, b"fumb37"));
        assert!(!contains(&hay, b"FuMB370"));
        assert_eq!(find(&hay, b""), None);
        assert_eq!(find(b"ab", b"abc"), None);
        assert_eq!(find(b"aab", b"ab"), Some(1));
        // A first byte that is no letter.
        assert!(contains_ignore_case(b"--#P33", b"#p33"));
    }
}
