//! Run-length codecs, `.RL` and `.RL2` (`notes/formats/rl.md`).
//!
//! Both start with a `u32` decoded size followed by tokens up to the end of the data. A
//! positive count `n` is followed by one byte repeated `n` times; a negative count `-n` is
//! followed by `n` literal bytes. `.RL` counts are signed 8-bit, `.RL2` counts signed
//! 16-bit. A zero count never occurs and is rejected.

use crate::FormatError;
use crate::reader::Reader;

/// Decodes an `.RL` stream (8-bit counts).
pub fn decode_rl(bytes: &[u8]) -> Result<Vec<u8>, FormatError> {
    decode(bytes, RL_EXPANSION, |r| r.u8().map(|b| i32::from(b as i8)))
}

/// Decodes an `.RL2` stream (16-bit little-endian counts).
pub fn decode_rl2(bytes: &[u8]) -> Result<Vec<u8>, FormatError> {
    decode(bytes, RL2_EXPANSION, |r| {
        r.u16().map(|b| i32::from(b as i16))
    })
}

/// Largest pre-allocation taken from the (untrusted) header count.
const MAX_PREALLOC: usize = 1 << 28;
/// Most output bytes per input byte of `.RL`: a 2-byte run token gives at most 127.
const RL_EXPANSION: usize = 64;
/// Most output bytes per input byte of `.RL2`: a 3-byte run token gives at most 32 767.
const RL2_EXPANSION: usize = 10_923;

/// The pre-allocation for `count` declared bytes from `remaining` input bytes that expand
/// at most `expansion` times: the header count is not trusted beyond what the data can give.
fn reserve(count: usize, remaining: usize, expansion: usize) -> usize {
    count
        .min(MAX_PREALLOC)
        .min(remaining.saturating_mul(expansion))
}

fn decode(
    bytes: &[u8],
    expansion: usize,
    token: impl Fn(&mut Reader<'_>) -> Result<i32, FormatError>,
) -> Result<Vec<u8>, FormatError> {
    let mut r = Reader::new(bytes, 0);
    let count = r.u32()? as usize;
    let mut out = Vec::with_capacity(reserve(count, r.remaining(), expansion));
    while out.len() < count {
        let at = r.offset();
        let n = token(&mut r)?;
        let len = n.unsigned_abs() as usize;
        if n == 0 {
            return Err(FormatError::invalid(at, "zero token"));
        }
        if len > count - out.len() {
            return Err(FormatError::invalid(
                at,
                format!("token of {len} bytes overruns the declared size {count}"),
            ));
        }
        if n > 0 {
            let v = r.u8()?;
            out.resize(out.len() + len, v);
        } else {
            out.extend_from_slice(r.bytes(len)?);
        }
    }
    if !r.is_empty() {
        return Err(FormatError::invalid(
            r.offset(),
            format!("{} bytes remain after {count} samples", r.remaining()),
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_count(n: u32, body: &[u8]) -> Vec<u8> {
        let mut v = n.to_le_bytes().to_vec();
        v.extend_from_slice(body);
        v
    }

    #[test]
    fn rl_runs_and_literals() {
        // literal 2 (-2), run of 3 x 0x65, literal 1
        let s = with_count(6, &[0xfe, 1, 2, 3, 0x65, 0xff, 9]);
        assert_eq!(decode_rl(&s).unwrap(), [1, 2, 0x65, 0x65, 0x65, 9]);
        assert_eq!(decode_rl(&with_count(0, &[])).unwrap(), Vec::<u8>::new());
        let big = with_count(127, &[0x7f, 0]);
        assert_eq!(decode_rl(&big).unwrap(), vec![0; 127]);
        let lit: Vec<u8> = std::iter::once(0x80).chain(0..128).collect();
        assert_eq!(decode_rl(&with_count(128, &lit)).unwrap().len(), 128);
    }

    #[test]
    fn rl_errors() {
        assert!(decode_rl(&[1, 0]).is_err());
        assert!(decode_rl(&with_count(3, &[3, 7, 0])).is_err()); // trailing byte
        assert!(decode_rl(&with_count(2, &[3, 7])).is_err()); // overrun
        assert!(decode_rl(&with_count(2, &[0xfd, 1, 2, 3])).is_err()); // literal overrun
        assert!(decode_rl(&with_count(3, &[2, 7])).is_err()); // ends early
        assert!(decode_rl(&with_count(3, &[0xfd, 1, 2])).is_err()); // truncated literal
        assert!(decode_rl(&with_count(3, &[2])).is_err()); // truncated run
        assert!(decode_rl(&with_count(1, &[0, 7])).is_err()); // zero token
        assert!(decode_rl(&with_count(u32::MAX, &[2, 7])).is_err());
    }

    #[test]
    fn rl2_runs_and_literals() {
        let mut body = vec![0x2c, 0x01, 1]; // 300 x 1
        body.extend([0xfe, 0xff, 5, 6]); // literal 2
        body.extend([0x01, 0x00, 9]); // run of 1
        let out = decode_rl2(&with_count(303, &body)).unwrap();
        assert_eq!(out.len(), 303);
        assert!(out[..300].iter().all(|&b| b == 1));
        assert_eq!(out[300..], [5, 6, 9]);
    }

    #[test]
    fn rle_reservation_follows_the_data_not_the_header() {
        // A few bytes declaring 4 GiB reserve no more than they can expand to.
        assert_eq!(reserve(u32::MAX as usize, 2, RL_EXPANSION), 128);
        assert_eq!(reserve(u32::MAX as usize, 3, RL2_EXPANSION), 32_769);
        assert_eq!(reserve(1000, 2, RL_EXPANSION), 128);
        assert_eq!(reserve(100, 2, RL_EXPANSION), 100);
        assert_eq!(reserve(usize::MAX, usize::MAX, RL2_EXPANSION), MAX_PREALLOC);
        // The longest runs still decode.
        assert_eq!(
            decode_rl(&with_count(127, &[0x7f, 3])).unwrap(),
            vec![3; 127]
        );
        let run = decode_rl2(&with_count(32_767, &[0xff, 0x7f, 4])).unwrap();
        assert_eq!(run, vec![4; 32_767]);
        assert!(decode_rl(&with_count(u32::MAX, &[0x7f, 3])).is_err());
    }

    #[test]
    fn rl2_errors() {
        assert!(decode_rl2(&with_count(3, &[0, 0, 1])).is_err()); // zero token
        assert!(decode_rl2(&with_count(2, &[3, 0, 1])).is_err()); // overrun
        assert!(decode_rl2(&with_count(2, &[2, 0, 1, 0])).is_err()); // trailing
        assert!(decode_rl2(&with_count(2, &[2, 0])).is_err()); // truncated
        assert!(decode_rl2(&with_count(2, &[2])).is_err()); // half a count
        assert!(decode_rl2(&with_count(2, &[0xfd, 0xff, 1, 2])).is_err());
    }
}
