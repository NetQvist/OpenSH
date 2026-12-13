//! Controller bodies that are not property trees: lip-sync keys (`notes/formats/controllers/overview.md`,
//! "Non-tree bodies"), `AnimationObject` and the keyframe tracks (`anm.md`).

use crate::FormatError;
use crate::container::ObjectId;
use crate::reader::Reader;
use crate::text::decode_cp1252;

/// One `LipsSyncMng` data record: a phrase or phoneme track (Confirmed layout).
#[derive(Debug, Clone, PartialEq)]
pub struct LipSyncPhrase {
    /// Phrase or phoneme-track name (e.g. `sil`).
    pub name: String,
    /// The `u32` after the name (0 in the data).
    pub unknown0: u32,
    /// Keys in file order; times are non-decreasing.
    pub keys: Vec<LipSyncKey>,
    /// The final shape after the last key.
    pub final_shape: i32,
}

/// A lip-sync key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LipSyncKey {
    /// Mouth-shape index: -1 or 1..8 (meaning of the values Likely; 8 = rest).
    pub shape: i32,
    /// Time (seconds, Likely).
    pub time: f32,
}

/// An `AnimationObject` body: an animation and the nodes its tracks drive (`anm.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimationObject {
    /// The `u32` before the name (0 in the data).
    pub unknown0: u32,
    /// Animation name.
    pub name: String,
    /// (track controller, driven node name) pairs.
    pub bindings: Vec<AnimationBinding>,
}

/// One entry of an [`AnimationObject`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimationBinding {
    /// Id of a transform (4) or morph (5) track controller.
    pub track: ObjectId,
    /// Name of the model node the track drives.
    pub node: String,
}

/// A keyframe track body (type-10 subtype 1, 2, 4 or 5; `anm.md`).
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// High byte of the kind word: flags, meaning Unknown (`0x80` common in `.anm`).
    pub flags: u8,
    /// The keys, by kind.
    pub keys: TrackKeys,
}

/// Track keys by kind (low byte of the kind word).
#[derive(Debug, Clone, PartialEq)]
pub enum TrackKeys {
    /// Kind 0: scalar keys (on light nodes; the animated quantity is Unknown).
    Scalar(Vec<ScalarKey>),
    /// Kind 1: position keys.
    Position(Vec<PositionKey>),
    /// Kind 2: rotation keys.
    Rotation(Vec<RotationKey>),
    /// Kind 4: a static transform.
    Transform(TransformTrack),
    /// Kind 5: vertex morph.
    Morph(MorphTrack),
}

/// Kind-0 key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScalarKey {
    /// Time (seconds, Likely).
    pub time: f32,
    /// Value.
    pub value: f32,
}

/// Kind-1 key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionKey {
    /// Time (seconds, Likely).
    pub time: f32,
    /// Position.
    pub position: [f32; 3],
}

/// Kind-2 key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotationKey {
    /// Time (seconds, Likely).
    pub time: f32,
    /// Unit quaternion; component order Unknown.
    pub rotation: [f32; 4],
}

/// Kind-4 body: 18 floats.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransformTrack {
    /// First 12 floats (zero in the samples, Unknown).
    pub unknown: [f32; 12],
    /// Translation, like a node's.
    pub translation: [f32; 3],
    /// Rotation (radians), like a node's.
    pub rotation: [f32; 3],
}

/// Kind-5 body.
#[derive(Debug, Clone, PartialEq)]
pub struct MorphTrack {
    /// (time, frame index) keys.
    pub keys: Vec<MorphKey>,
    /// The frames.
    pub frames: MorphFrames,
}

/// Kind-5 key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MorphKey {
    /// Time (seconds, Likely).
    pub time: f32,
    /// Index into the frames.
    pub frame: u16,
}

/// Morph frame data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MorphFrames {
    /// `u32 F`, `u32 V`, then F × (8-byte header + V × u16), as in `anm.md`.
    Frames {
        /// Vertices per frame (V).
        vertex_count: u32,
        /// The F frames.
        frames: Vec<MorphFrame>,
    },
    /// Bytes after the keys that do not follow the size rule (11 stock `.anm` tracks).
    Raw(Vec<u8>),
}

/// One morph frame; the packed data is Unknown (quantised deltas, Likely).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MorphFrame {
    /// 8-byte frame header (Unknown).
    pub header: [u8; 8],
    /// V packed per-vertex values.
    pub data: Vec<u16>,
}

/// Reads a NUL-terminated string (the NUL is consumed).
fn zstring(r: &mut Reader<'_>) -> Result<String, FormatError> {
    let rest = r.clone().rest();
    let n = rest
        .iter()
        .position(|&b| b == 0)
        .ok_or_else(|| FormatError::invalid(r.offset(), "string without NUL"))?;
    let s = decode_cp1252(r.bytes(n)?);
    r.u8()?;
    Ok(s)
}

fn f32s<const N: usize>(r: &mut Reader<'_>) -> Result<[f32; N], FormatError> {
    let mut a = [0f32; N];
    for v in &mut a {
        *v = r.f32()?;
    }
    Ok(a)
}

fn expect_rest(r: &Reader<'_>, needed: usize, what: &str) -> Result<(), FormatError> {
    if r.remaining() != needed {
        return Err(FormatError::invalid(
            r.offset(),
            format!(
                "{what}: {} bytes left, layout needs {needed}",
                r.remaining()
            ),
        ));
    }
    Ok(())
}

/// Decodes a `LipsSyncMng` data record (after the 16 common bytes).
pub(crate) fn decode_lip_sync(body: &[u8]) -> Result<LipSyncPhrase, FormatError> {
    let mut r = Reader::new(body, 0);
    let name = zstring(&mut r)?;
    let unknown0 = r.u32()?;
    let rest = r.remaining();
    if rest < 4 || !(rest - 4).is_multiple_of(8) {
        return Err(FormatError::invalid(
            r.offset(),
            format!("lip-sync keys: {rest} bytes is not 8k + 4"),
        ));
    }
    let keys = (0..(rest - 4) / 8)
        .map(|_| {
            Ok(LipSyncKey {
                shape: r.u32()? as i32,
                time: r.f32()?,
            })
        })
        .collect::<Result<_, FormatError>>()?;
    Ok(LipSyncPhrase {
        name,
        unknown0,
        keys,
        final_shape: r.u32()? as i32,
    })
}

/// Decodes an `AnimationObject` body.
pub(crate) fn decode_animation_object(body: &[u8]) -> Result<AnimationObject, FormatError> {
    let mut r = Reader::new(body, 0);
    let unknown0 = r.u32()?;
    let name = zstring(&mut r)?;
    let mut bindings = Vec::new();
    while !r.is_empty() {
        bindings.push(AnimationBinding {
            track: ObjectId(r.u64()?),
            node: zstring(&mut r)?,
        });
    }
    Ok(AnimationObject {
        unknown0,
        name,
        bindings,
    })
}

/// Decodes a keyframe track body.
pub(crate) fn decode_track(body: &[u8]) -> Result<Track, FormatError> {
    let mut r = Reader::new(body, 0);
    let kind_word = r.u16()?;
    let count = r.u16()? as usize;
    let [kind, flags] = kind_word.to_le_bytes();
    let keys = match kind {
        0 => {
            expect_rest(&r, count * 8, "scalar track")?;
            TrackKeys::Scalar(
                (0..count)
                    .map(|_| {
                        Ok(ScalarKey {
                            time: r.f32()?,
                            value: r.f32()?,
                        })
                    })
                    .collect::<Result<_, FormatError>>()?,
            )
        }
        1 => {
            expect_rest(&r, count * 16, "position track")?;
            TrackKeys::Position(
                (0..count)
                    .map(|_| {
                        Ok(PositionKey {
                            time: r.f32()?,
                            position: r.vec3()?,
                        })
                    })
                    .collect::<Result<_, FormatError>>()?,
            )
        }
        2 => {
            expect_rest(&r, count * 20, "rotation track")?;
            TrackKeys::Rotation(
                (0..count)
                    .map(|_| {
                        Ok(RotationKey {
                            time: r.f32()?,
                            rotation: f32s::<4>(&mut r)?,
                        })
                    })
                    .collect::<Result<_, FormatError>>()?,
            )
        }
        4 => {
            if count != 0 {
                return Err(FormatError::invalid(2, "transform track with keys"));
            }
            expect_rest(&r, 72, "transform track")?;
            TrackKeys::Transform(TransformTrack {
                unknown: f32s::<12>(&mut r)?,
                translation: r.vec3()?,
                rotation: r.vec3()?,
            })
        }
        5 => {
            let keys = (0..count)
                .map(|_| {
                    Ok(MorphKey {
                        time: r.f32()?,
                        frame: r.u16()?,
                    })
                })
                .collect::<Result<_, FormatError>>()?;
            let rest = r.rest();
            TrackKeys::Morph(MorphTrack {
                keys,
                frames: morph_frames(rest).unwrap_or_else(|| MorphFrames::Raw(rest.to_vec())),
            })
        }
        k => {
            return Err(FormatError::invalid(0, format!("unknown track kind {k}")));
        }
    };
    Ok(Track { flags, keys })
}

/// The frames of a morph track if they follow the size rule exactly.
fn morph_frames(bytes: &[u8]) -> Option<MorphFrames> {
    let mut r = Reader::new(bytes, 0);
    let f = r.u32().ok()? as usize;
    let v = r.u32().ok()?;
    let frame_size = 8 + 2 * v as usize;
    if f.checked_mul(frame_size)? != r.remaining() {
        return None;
    }
    let frames = (0..f)
        .map(|_| {
            let mut header = [0u8; 8];
            header.copy_from_slice(r.bytes(8).ok()?);
            let data = r
                .array(v as usize, 2)
                .ok()?
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            Some(MorphFrame { header, data })
        })
        .collect::<Option<_>>()?;
    Some(MorphFrames::Frames {
        vertex_count: v,
        frames,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn le(parts: &[&[u8]]) -> Vec<u8> {
        parts.concat()
    }

    #[test]
    fn lip_sync() {
        let b = le(&[
            b"sil\0",
            &0u32.to_le_bytes(),
            &1i32.to_le_bytes(),
            &0.25f32.to_le_bytes(),
            &8i32.to_le_bytes(),
        ]);
        let p = decode_lip_sync(&b).unwrap();
        assert_eq!(p.name, "sil");
        assert_eq!(
            p.keys,
            [LipSyncKey {
                shape: 1,
                time: 0.25
            }]
        );
        assert_eq!(p.final_shape, 8);
        assert!(decode_lip_sync(&b[..b.len() - 1]).is_err());
        assert!(decode_lip_sync(b"sil").is_err());
    }

    #[test]
    fn animation_object() {
        let b = le(&[
            &0u32.to_le_bytes(),
            b"anim\0",
            &7u64.to_le_bytes(),
            b"node\0",
        ]);
        let a = decode_animation_object(&b).unwrap();
        assert_eq!(a.name, "anim");
        assert_eq!(
            a.bindings,
            [AnimationBinding {
                track: ObjectId(7),
                node: "node".into()
            }]
        );
        assert!(decode_animation_object(&b[..b.len() - 1]).is_err());
    }

    #[test]
    fn tracks() {
        let pos = le(&[
            &0x8001u16.to_le_bytes(),
            &1u16.to_le_bytes(),
            &[0.5f32, 1.0, 2.0, 3.0].map(f32::to_le_bytes).concat(),
        ]);
        let t = decode_track(&pos).unwrap();
        assert_eq!(t.flags, 0x80);
        assert_eq!(
            t.keys,
            TrackKeys::Position(vec![PositionKey {
                time: 0.5,
                position: [1.0, 2.0, 3.0]
            }])
        );
        assert!(decode_track(&pos[..pos.len() - 4]).is_err());

        let mut xf = le(&[&4u16.to_le_bytes(), &0u16.to_le_bytes()]);
        xf.extend((0..18).flat_map(|i| (i as f32).to_le_bytes()));
        let TrackKeys::Transform(x) = decode_track(&xf).unwrap().keys else {
            panic!()
        };
        assert_eq!(x.translation, [12.0, 13.0, 14.0]);
        assert_eq!(x.rotation, [15.0, 16.0, 17.0]);

        // Morph: 1 key, 1 frame of 2 vertices.
        let morph = le(&[
            &5u16.to_le_bytes(),
            &1u16.to_le_bytes(),
            &0.0f32.to_le_bytes(),
            &0u16.to_le_bytes(),
            &1u32.to_le_bytes(),
            &2u32.to_le_bytes(),
            &[1, 2, 3, 4, 5, 6, 7, 8],
            &[9, 0, 10, 0],
        ]);
        let TrackKeys::Morph(m) = decode_track(&morph).unwrap().keys else {
            panic!()
        };
        assert_eq!(
            m.frames,
            MorphFrames::Frames {
                vertex_count: 2,
                frames: vec![MorphFrame {
                    header: [1, 2, 3, 4, 5, 6, 7, 8],
                    data: vec![9, 10]
                }]
            }
        );
        let TrackKeys::Morph(m) = decode_track(&morph[..morph.len() - 1]).unwrap().keys else {
            panic!()
        };
        assert!(matches!(m.frames, MorphFrames::Raw(_)));
        assert!(decode_track(&[9, 0, 0, 0]).is_err());

        let scalar = le(&[
            &0x0200u16.to_le_bytes(),
            &1u16.to_le_bytes(),
            &[0.0f32, 1.5].map(f32::to_le_bytes).concat(),
        ]);
        let t = decode_track(&scalar).unwrap();
        assert_eq!(t.flags, 2);
        assert_eq!(
            t.keys,
            TrackKeys::Scalar(vec![ScalarKey {
                time: 0.0,
                value: 1.5
            }])
        );
    }
}
