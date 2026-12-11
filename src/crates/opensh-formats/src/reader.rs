//! Bounds-checked little-endian cursor used by the binary parsers.

use crate::FormatError;
use crate::text::decode_cp1252;

#[derive(Debug, Clone)]
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    /// Offset of `data[0]` in the whole buffer, for error messages.
    base: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(data: &'a [u8], base: usize) -> Self {
        Reader { data, pos: 0, base }
    }

    /// Absolute offset of the cursor (base + position).
    pub(crate) fn offset(&self) -> usize {
        self.base + self.pos
    }

    pub(crate) fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.remaining() == 0
    }

    pub(crate) fn bytes(&mut self, n: usize) -> Result<&'a [u8], FormatError> {
        if n > self.remaining() {
            return Err(FormatError::Truncated {
                offset: self.offset(),
                needed: n,
                available: self.remaining(),
            });
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    /// `count` items of `size` bytes, with overflow-safe size computation.
    pub(crate) fn array(&mut self, count: usize, size: usize) -> Result<&'a [u8], FormatError> {
        let n = count.checked_mul(size).ok_or_else(|| {
            FormatError::invalid(
                self.offset(),
                format!("array of {count} × {size} overflows"),
            )
        })?;
        self.bytes(n)
    }

    pub(crate) fn rest(&mut self) -> &'a [u8] {
        let s = &self.data[self.pos..];
        self.pos = self.data.len();
        s
    }

    pub(crate) fn u8(&mut self) -> Result<u8, FormatError> {
        Ok(self.bytes(1)?[0])
    }

    pub(crate) fn u16(&mut self) -> Result<u16, FormatError> {
        let b = self.bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub(crate) fn u32(&mut self) -> Result<u32, FormatError> {
        let b = self.bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub(crate) fn u64(&mut self) -> Result<u64, FormatError> {
        let b = self.bytes(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(u64::from_le_bytes(a))
    }

    pub(crate) fn f32(&mut self) -> Result<f32, FormatError> {
        Ok(f32::from_bits(self.u32()?))
    }

    pub(crate) fn vec3(&mut self) -> Result<[f32; 3], FormatError> {
        Ok([self.f32()?, self.f32()?, self.f32()?])
    }

    /// A string that is the last field of a record: up to a NUL (consumed) or, if there is
    /// none, to the end of the data (some mod-written files omit the final NUL).
    pub(crate) fn last_string(&mut self) -> String {
        let rest = self.rest();
        let len = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
        let s = decode_cp1252(&rest[..len]);
        // Bytes after the NUL are left unconsumed so that the caller can reject them.
        self.pos -= rest.len() - (len + 1).min(rest.len());
        s
    }
}

/// Splits `data` into little-endian `f32` triples (length must be a multiple of 12).
pub(crate) fn vec3s(data: &[u8]) -> Vec<[f32; 3]> {
    data.chunks_exact(12)
        .map(|c| {
            let f = |i: usize| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]);
            [f(0), f(4), f(8)]
        })
        .collect()
}

/// Splits `data` into little-endian `u16` triples (length must be a multiple of 6).
pub(crate) fn u16x3s(data: &[u8]) -> Vec<[u16; 3]> {
    data.chunks_exact(6)
        .map(|c| {
            [
                u16::from_le_bytes([c[0], c[1]]),
                u16::from_le_bytes([c[2], c[3]]),
                u16::from_le_bytes([c[4], c[5]]),
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_bounds() {
        let data = [1, 0, 2, 0, 0, 0, b'a', b'b', 0, 9];
        let mut r = Reader::new(&data, 100);
        assert_eq!(r.u16().unwrap(), 1);
        assert_eq!(r.u32().unwrap(), 2);
        assert_eq!(r.bytes(3).unwrap(), b"ab\0");
        assert_eq!(r.offset(), 109);
        assert!(matches!(
            r.u16(),
            Err(FormatError::Truncated {
                offset: 109,
                needed: 2,
                available: 1
            })
        ));
        assert_eq!(r.u8().unwrap(), 9);
        assert!(r.is_empty());
        assert!(Reader::new(&[], 0).array(usize::MAX, 2).is_err());
        let mut r = Reader::new(b"ab", 0);
        assert_eq!(r.last_string(), "ab");
        assert!(r.is_empty());
        let mut r = Reader::new(b"ab\0c", 0);
        assert_eq!(r.last_string(), "ab");
        assert_eq!(r.remaining(), 1);
    }
}
