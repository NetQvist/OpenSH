//! Truevision TGA images (`notes/formats/tga.md`), decoded to RGBA8 with the first row at
//! the top.
//!
//! Supports every variant found in the three data sets: image types 1/2/3 (colour-mapped,
//! true-colour, grey) and their RLE forms 9/10/11; pixel depths 8, 15/16, 24, 32; colour
//! maps of 15/16/24/32-bit entries; bottom-left and top-left origins. Anything after the
//! pixel data (extension areas, footers, stale duplicates) is ignored.
//!
//! 16-bit colours (pixels and colour-map entries) are opaque: their alpha bit is ignored
//! (`notes/formats/tga.md`, "Alpha bits"). A run-length image reserves no more than its
//! remaining packets can expand to, so a huge header in a small file costs nothing.

use crate::FormatError;
use crate::reader::Reader;

/// Largest accepted image (pixels), to bound allocations on corrupt headers.
pub const MAX_PIXELS: usize = 1 << 26;

/// The 18-byte TGA header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Length of the image-ID field after the header.
    pub id_length: u8,
    /// 0 = no colour map, 1 = colour map present.
    pub color_map_type: u8,
    /// 1/2/3 uncompressed (mapped/true-colour/grey), 9/10/11 RLE.
    pub image_type: u8,
    /// Index of the first colour-map entry.
    pub map_first: u16,
    /// Number of colour-map entries.
    pub map_length: u16,
    /// Bits per colour-map entry.
    pub map_depth: u8,
    /// Width in pixels.
    pub width: u16,
    /// Height in pixels.
    pub height: u16,
    /// Bits per pixel.
    pub depth: u8,
    /// Image descriptor: bits 0–3 alpha bits, bit 4 right-to-left, bit 5 top-to-bottom.
    pub descriptor: u8,
}

impl Header {
    /// Parses the header from the start of a TGA file.
    pub fn parse(bytes: &[u8]) -> Result<Header, FormatError> {
        let mut r = Reader::new(bytes, 0);
        let id_length = r.u8()?;
        let color_map_type = r.u8()?;
        let image_type = r.u8()?;
        let map_first = r.u16()?;
        let map_length = r.u16()?;
        let map_depth = r.u8()?;
        let _x_origin = r.u16()?;
        let _y_origin = r.u16()?;
        let width = r.u16()?;
        let height = r.u16()?;
        let depth = r.u8()?;
        let descriptor = r.u8()?;
        Ok(Header {
            id_length,
            color_map_type,
            image_type,
            map_first,
            map_length,
            map_depth,
            width,
            height,
            depth,
            descriptor,
        })
    }

    /// Number of alpha bits per pixel (descriptor bits 0–3).
    pub fn alpha_bits(&self) -> u8 {
        self.descriptor & 0x0F
    }

    /// True if the first stored row is the top row.
    pub fn top_to_bottom(&self) -> bool {
        self.descriptor & 0x20 != 0
    }

    /// True if pixels within a row are stored right to left.
    pub fn right_to_left(&self) -> bool {
        self.descriptor & 0x10 != 0
    }

    /// True for the RLE image types 9, 10, 11.
    pub fn is_rle(&self) -> bool {
        self.image_type >= 9
    }

    /// True when the colours are stored in 15 or 16 bits: true-colour pixels of that depth,
    /// or a colour map of such entries. Their alpha bit is ignored (the picture decodes
    /// opaque), so the decoded alpha carries nothing.
    pub fn sixteen_bit_colour(&self) -> bool {
        match self.image_type {
            2 | 10 => matches!(self.depth, 15 | 16),
            1 | 9 => self.color_map_type == 1 && matches!(self.map_depth, 15 | 16),
            _ => false,
        }
    }
}

/// A decoded image: RGBA8, rows from top to bottom, no padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width × height × 4` bytes, R G B A.
    pub rgba: Vec<u8>,
}

/// Decodes a TGA file.
pub fn decode(bytes: &[u8]) -> Result<Image, FormatError> {
    decode_with_header(bytes).map(|(_, image)| image)
}

/// Decodes a TGA file and also returns its header.
pub fn decode_with_header(bytes: &[u8]) -> Result<(Header, Image), FormatError> {
    let h = Header::parse(bytes)?;
    let (w, ht) = (h.width as usize, h.height as usize);
    let pixels = w * ht;
    if pixels == 0 {
        return Err(FormatError::invalid(12, "image has zero width or height"));
    }
    if pixels > MAX_PIXELS {
        return Err(FormatError::invalid(
            12,
            format!("image too large: {w}×{ht}"),
        ));
    }
    let kind = match h.image_type {
        1 | 9 => Kind::Mapped,
        2 | 10 => Kind::TrueColor,
        3 | 11 => Kind::Grey,
        t => {
            return Err(FormatError::invalid(
                2,
                format!("unsupported image type {t}"),
            ));
        }
    };
    let bpp = match (kind, h.depth) {
        (Kind::Mapped, 8 | 16) | (Kind::Grey, 8 | 16) => h.depth as usize / 8,
        (Kind::TrueColor, 15 | 16) => 2,
        (Kind::TrueColor, 24 | 32) => h.depth as usize / 8,
        (_, d) => {
            return Err(FormatError::invalid(
                16,
                format!(
                    "unsupported pixel depth {d} for image type {}",
                    h.image_type
                ),
            ));
        }
    };

    let mut r = Reader::new(bytes, 0);
    r.bytes(18)?;
    r.bytes(h.id_length as usize)?;
    let map = if h.color_map_type == 1 {
        read_map(&mut r, &h)?
    } else {
        Vec::new()
    };
    if kind == Kind::Mapped && map.is_empty() {
        return Err(FormatError::invalid(
            1,
            "colour-mapped image without colour map",
        ));
    }

    let raw_owned;
    let raw: &[u8] = if h.is_rle() {
        raw_owned = decode_rle(&mut r, pixels, bpp)?;
        &raw_owned
    } else {
        r.array(pixels, bpp)?
    };

    let rgba = convert_pixels(&h, kind, raw, bpp, &map, r.offset())?;
    Ok((
        h,
        Image {
            width: w as u32,
            height: ht as u32,
            rgba,
        },
    ))
}

/// Converts the raw pixel bytes to RGBA8 rows (top to bottom); `offset` is where the pixel
/// data ended in the file, for the error of a colour index outside the map.
fn convert_pixels(
    h: &Header,
    kind: Kind,
    raw: &[u8],
    bpp: usize,
    map: &[[u8; 4]],
    offset: usize,
) -> Result<Vec<u8>, FormatError> {
    let (w, ht) = (h.width as usize, h.height as usize);
    let pixels = w * ht;
    let alpha = h.alpha_bits() > 0 || (kind == Kind::TrueColor && fourth_byte_used(raw, bpp));
    let mut rgba = vec![0u8; pixels * 4];
    // Row by row: the stored rows go bottom up unless the descriptor says top down; a
    // right-to-left image is mirrored after its row is converted.
    for (row, src) in raw.chunks_exact(w * bpp).enumerate() {
        let y = if h.top_to_bottom() { row } else { ht - 1 - row };
        let dst = &mut rgba[y * w * 4..(y + 1) * w * 4];
        let out = dst.chunks_exact_mut(4).zip(src.chunks_exact(bpp));
        match (kind, bpp) {
            (Kind::TrueColor, 3) => {
                for (d, s) in out {
                    d.copy_from_slice(&[s[2], s[1], s[0], 255]);
                }
            }
            (Kind::TrueColor, 4) if alpha => {
                for (d, s) in out {
                    d.copy_from_slice(&[s[2], s[1], s[0], s[3]]);
                }
            }
            (Kind::TrueColor, _) => {
                for (d, s) in out {
                    d.copy_from_slice(&true_color(s, alpha));
                }
            }
            (Kind::Grey, _) => {
                for (d, s) in out {
                    let a = if s.len() == 2 && alpha { s[1] } else { 255 };
                    d.copy_from_slice(&[s[0], s[0], s[0], a]);
                }
            }
            (Kind::Mapped, _) => {
                for (d, s) in out {
                    let index = if bpp == 1 {
                        s[0] as usize
                    } else {
                        u16::from_le_bytes([s[0], s[1]]) as usize
                    };
                    let slot = index.checked_sub(h.map_first as usize);
                    match slot.and_then(|i| map.get(i)) {
                        Some(c) => d.copy_from_slice(c),
                        None => {
                            return Err(FormatError::invalid(
                                offset,
                                format!("colour index {index} outside the colour map"),
                            ));
                        }
                    }
                }
            }
        }
        if h.right_to_left() {
            for x in 0..w / 2 {
                let (a, b) = (x * 4, (w - 1 - x) * 4);
                for k in 0..4 {
                    dst.swap(a + k, b + k);
                }
            }
        }
    }
    Ok(rgba)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Mapped,
    TrueColor,
    Grey,
}

/// Whether 32-bit pixels (`size` 4) carry alpha in their fourth byte although the
/// descriptor declares no alpha bits: some data files do (particle sprites such as
/// bubbles and halos, cursors; `notes/formats/tga.md`, "Alpha bits"). A fourth byte that
/// is zero everywhere is unused padding, and the image is opaque.
fn fourth_byte_used(stored: &[u8], size: usize) -> bool {
    size == 4 && stored.chunks_exact(4).any(|p| p[3] != 0)
}

/// Converts one stored true-colour pixel (BGR / BGRA / 16-bit ARGB1555) to RGBA. A 16-bit
/// colour is opaque whatever its alpha bit and the descriptor say: every 16-bit file of the
/// data declares one alpha bit and leaves it clear in every pixel (`notes/formats/tga.md`,
/// "Alpha bits"), so honouring it would draw the whole picture transparent.
fn true_color(px: &[u8], alpha: bool) -> [u8; 4] {
    match px.len() {
        2 => {
            let v = u16::from_le_bytes([px[0], px[1]]);
            let five = |s: u16| {
                let c = ((v >> s) & 0x1F) as u8;
                (c << 3) | (c >> 2)
            };
            [five(10), five(5), five(0), 255]
        }
        3 => [px[2], px[1], px[0], 255],
        _ => [px[2], px[1], px[0], if alpha { px[3] } else { 255 }],
    }
}

fn read_map(r: &mut Reader<'_>, h: &Header) -> Result<Vec<[u8; 4]>, FormatError> {
    let entry = match h.map_depth {
        15 | 16 => 2,
        24 => 3,
        32 => 4,
        d => {
            return Err(FormatError::invalid(
                7,
                format!("unsupported colour-map entry depth {d}"),
            ));
        }
    };
    let data = r.array(h.map_length as usize, entry)?;
    let alpha = h.alpha_bits() > 0 || fourth_byte_used(data, entry);
    Ok(data
        .chunks_exact(entry)
        .map(|c| true_color(c, alpha))
        .collect())
}

/// Expands RLE packets to exactly `pixels` stored pixels. A packet that runs past the last
/// pixel is cut off (never seen in the data, but harmless). The buffer reserved up front is
/// what the remaining bytes can expand to at most ([`rle_reserve`]), not what the header
/// asks for: a huge header over a few bytes fails on the missing packets without a large
/// allocation.
fn decode_rle(r: &mut Reader<'_>, pixels: usize, bpp: usize) -> Result<Vec<u8>, FormatError> {
    let total = pixels * bpp;
    let mut out = Vec::with_capacity(rle_reserve(total, r.remaining()));
    while out.len() < total {
        let head = r.u8()?;
        let count = (head & 0x7F) as usize + 1;
        if head & 0x80 != 0 {
            let px = r.bytes(bpp)?;
            for _ in 0..count {
                out.extend_from_slice(px);
            }
        } else {
            out.extend_from_slice(r.array(count, bpp)?);
        }
    }
    out.truncate(total);
    Ok(out)
}

/// Most stored bytes RLE packets in `remaining` input bytes can expand to, capped at the
/// `total` the image needs. A packet's header byte and one pixel (at least 2 bytes) give at
/// most 128 pixels, so the output is under 128 bytes per input byte.
fn rle_reserve(total: usize, remaining: usize) -> usize {
    total.min(remaining.saturating_mul(128))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(image_type: u8, depth: u8, descriptor: u8, w: u16, h: u16) -> Vec<u8> {
        let mut v = vec![0, 0, image_type, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        v.extend_from_slice(&w.to_le_bytes());
        v.extend_from_slice(&h.to_le_bytes());
        v.push(depth);
        v.push(descriptor);
        v
    }

    #[test]
    fn true_color_bottom_left_origin() {
        // 2×2, 24-bit, bottom row stored first: blue, green / red, white.
        let mut f = header(2, 24, 0, 2, 2);
        f.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);
        let img = decode(&f).unwrap();
        assert_eq!((img.width, img.height), (2, 2));
        assert_eq!(&img.rgba[0..4], &[255, 0, 0, 255]); // top-left: red
        assert_eq!(&img.rgba[4..8], &[255, 255, 255, 255]);
        assert_eq!(&img.rgba[8..12], &[0, 0, 255, 255]); // bottom-left: blue
        assert_eq!(&img.rgba[12..16], &[0, 255, 0, 255]);
    }

    #[test]
    fn rgba32_top_left_and_alpha_bits() {
        let mut f = header(2, 32, 0x28, 1, 1);
        f.extend_from_slice(&[1, 2, 3, 4]);
        assert_eq!(decode(&f).unwrap().rgba, [3, 2, 1, 4]);
        // No alpha bits declared, fourth byte zero everywhere: padding, opaque.
        let mut f = header(2, 32, 0x20, 2, 1);
        f.extend_from_slice(&[1, 2, 3, 0, 4, 5, 6, 0]);
        assert_eq!(decode(&f).unwrap().rgba, [3, 2, 1, 255, 6, 5, 4, 255]);
        // No alpha bits declared, but the fourth byte varies: it is the alpha.
        let mut f = header(2, 32, 0x20, 2, 1);
        f.extend_from_slice(&[1, 2, 3, 0, 4, 5, 6, 90]);
        assert_eq!(decode(&f).unwrap().rgba, [3, 2, 1, 0, 6, 5, 4, 90]);
    }

    #[test]
    fn rle_packets_cross_rows() {
        // 3×2 top-left, RLE true-colour 24: run of 4 grey, then 2 raw pixels.
        let mut f = header(10, 24, 0x20, 3, 2);
        f.extend_from_slice(&[0x83, 9, 9, 9, 0x01, 1, 2, 3, 4, 5, 6]);
        f.extend_from_slice(b"\0\0\0\0\0\0\0\0TRUEVISION-XFILE.\0");
        let img = decode(&f).unwrap();
        assert_eq!(&img.rgba[12..16], &[9, 9, 9, 255]); // 4th pixel: row 1 col 0
        assert_eq!(&img.rgba[16..24], &[3, 2, 1, 255, 6, 5, 4, 255]);
    }

    #[test]
    fn colour_mapped_and_grey_and_16bit() {
        // Mapped: map of 2 BGR entries starting at index 0, 1×2 pixels.
        let mut f = vec![0, 1, 1, 0, 0, 2, 0, 24, 0, 0, 0, 0, 1, 0, 2, 0, 8, 0x20];
        f.extend_from_slice(&[10, 20, 30, 40, 50, 60, 1, 0]);
        assert_eq!(decode(&f).unwrap().rgba, [60, 50, 40, 255, 30, 20, 10, 255]);
        let mut g = header(3, 8, 0x20, 1, 1);
        g.push(77);
        assert_eq!(decode(&g).unwrap().rgba, [77, 77, 77, 255]);
        // 16-bit ARGB1555 with 1 alpha bit declared: pure red, alpha bit clear → still
        // opaque (the bit is ignored); set, the same.
        let mut s = header(2, 16, 0x21, 1, 2);
        s.extend_from_slice(&0x7C00u16.to_le_bytes());
        s.extend_from_slice(&0xFC00u16.to_le_bytes());
        assert_eq!(decode(&s).unwrap().rgba, [255, 0, 0, 255, 255, 0, 0, 255]);
    }

    #[test]
    fn sixteen_bit_pictures_are_opaque() {
        // RLE true-colour 16-bit, one alpha bit declared, clear in every pixel: 2×2 of green.
        let mut f = header(10, 16, 0x21, 2, 2);
        f.push(0x83);
        f.extend_from_slice(&0x03E0u16.to_le_bytes());
        let (h, img) = decode_with_header(&f).unwrap();
        assert!(h.sixteen_bit_colour());
        assert!(img.rgba.chunks_exact(4).all(|p| p == [0, 255, 0, 255]));
        // A colour map of 16-bit entries, alpha bit clear: opaque too.
        let mut m = vec![0, 1, 1, 0, 0, 2, 0, 16, 0, 0, 0, 0, 2, 0, 1, 0, 8, 0x21];
        m.extend_from_slice(&0x7C00u16.to_le_bytes());
        m.extend_from_slice(&0x001Fu16.to_le_bytes());
        m.extend_from_slice(&[1, 0]);
        let (h, img) = decode_with_header(&m).unwrap();
        assert!(h.sixteen_bit_colour());
        assert_eq!(img.rgba, [0, 0, 255, 255, 255, 0, 0, 255]);
        // Other depths keep their alpha.
        assert!(
            !Header::parse(&header(2, 32, 8, 1, 1))
                .unwrap()
                .sixteen_bit_colour()
        );
        assert!(
            !Header::parse(&header(3, 16, 8, 1, 1))
                .unwrap()
                .sixteen_bit_colour()
        );
    }

    #[test]
    fn rle_reservation_follows_the_data_not_the_header() {
        // A header of 8,192 × 8,192 (the largest accepted) over two bytes of packets.
        assert_eq!(rle_reserve(8192 * 8192 * 4, 2), 256);
        assert_eq!(rle_reserve(12, 1000), 12);
        assert_eq!(rle_reserve(usize::MAX, usize::MAX), usize::MAX);
        let mut f = header(10, 32, 8, 8192, 8192);
        f.extend_from_slice(&[0xFF, 1, 2, 3, 4]);
        assert!(decode(&f).is_err());
    }

    #[test]
    fn every_origin_and_depth_lands_where_a_per_pixel_copy_puts_it() {
        // 3×2 images in each corner order and depth, against the plain per-pixel placement.
        for (depth, bpp) in [(24u8, 3usize), (32, 4), (16, 2)] {
            for origin in [0u8, 0x10, 0x20, 0x30] {
                let mut f = header(2, depth, origin | if bpp == 4 { 8 } else { 0 }, 3, 2);
                let stored: Vec<u8> = (0..6 * bpp as u8).map(|i| i.wrapping_mul(37) | 1).collect();
                f.extend_from_slice(&stored);
                let img = decode(&f).unwrap();
                let h = Header::parse(&f).unwrap();
                let mut want = vec![0u8; 6 * 4];
                for (i, px) in stored.chunks_exact(bpp).enumerate() {
                    let (row, col) = (i / 3, i % 3);
                    let y = if h.top_to_bottom() { row } else { 1 - row };
                    let x = if h.right_to_left() { 2 - col } else { col };
                    let o = (y * 3 + x) * 4;
                    want[o..o + 4].copy_from_slice(&true_color(px, h.alpha_bits() > 0));
                }
                assert_eq!(img.rgba, want, "depth {depth}, origin {origin:#x}");
            }
        }
    }

    #[test]
    fn rejects_bad_input() {
        assert!(decode(&[0; 5]).is_err());
        assert!(decode(&header(2, 24, 0, 0, 1)).is_err());
        assert!(decode(&header(2, 24, 0, 2, 2)).is_err()); // pixels missing
        assert!(decode(&header(7, 24, 0, 1, 1)).is_err());
        let mut f = header(1, 8, 0, 1, 1); // mapped without map
        f.push(0);
        assert!(decode(&f).is_err());
    }
}
