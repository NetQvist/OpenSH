//! Parsing the records of a scene file into meshes, materials, nodes and controllers.

use super::*;

pub(super) fn parse_mesh(r: &mut Reader<'_>) -> Result<Mesh, FormatError> {
    let id = ObjectId(r.u64()?);
    let unknown8 = r.u8()?;
    let nv = r.u32()? as usize;
    let positions = vec3s(r.array(nv, 12)?);
    let nf = r.u32()? as usize;
    let faces = r
        .array(nf, 13)?
        .chunks_exact(13)
        .map(|c| {
            let u = |i: usize| u16::from_le_bytes([c[i], c[i + 1]]);
            Face {
                positions: [u(0), u(2), u(4)],
                uvs: [u(6), u(8), u(10)],
                material: c[12],
            }
        })
        .collect();
    let nt = r.u32()? as usize;
    let uvs = r
        .array(nt, 8)?
        .chunks_exact(8)
        .map(|c| {
            [
                f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
                f32::from_le_bytes([c[4], c[5], c[6], c[7]]),
            ]
        })
        .collect();
    let mut uv_channels = Vec::new();
    let mut normals = None;
    while !r.is_empty() {
        let at = r.offset();
        match r.bytes(4)? {
            b"TMAP" => {
                let count = r.u8()?;
                for _ in 0..count {
                    let channel = r.u8()?;
                    uv_channels.push(UvChannel {
                        channel,
                        faces: u16x3s(r.array(nf, 6)?),
                    });
                }
            }
            b"NORM" => normals = Some(vec3s(r.array(nv, 12)?)),
            tag => {
                return Err(FormatError::invalid(
                    at,
                    format!("unknown mesh section {:?}", String::from_utf8_lossy(tag)),
                ));
            }
        }
    }
    Ok(Mesh {
        id,
        unknown8,
        positions,
        faces,
        uvs,
        uv_channels,
        normals,
    })
}

pub(super) fn parse_material(r: &mut Reader<'_>) -> Result<Material, FormatError> {
    let id = ObjectId(r.u64()?);
    let opacity = r.u8()?;
    let d = r.bytes(3)?;
    let unknown12 = r.u8()?;
    let s = r.bytes(3)?;
    let specular_level = r.u8()?;
    let glossiness = r.u8()?;
    let unknown18 = r.u8()?;
    let _zero19 = r.u8()?;
    let texture_flags = r.u32()?;
    let file_size = r.u32()?;
    let texture = if r.is_empty() {
        None
    } else {
        Some(parse_texture_tail(r, file_size)?)
    };
    Ok(Material {
        id,
        opacity,
        diffuse: [d[0], d[1], d[2]],
        unknown12,
        specular: [s[0], s[1], s[2]],
        specular_level,
        glossiness,
        unknown18,
        texture_flags,
        texture,
    })
}

/// Hash, a zero word and the file name, after the file size.
pub(super) fn parse_texture_tail(
    r: &mut Reader<'_>,
    file_size: u32,
) -> Result<TextureRef, FormatError> {
    let hash = r.u32()?;
    let _zero = r.u32()?;
    let name = r.last_string();
    Ok(TextureRef {
        name,
        file_size,
        hash,
        embedded: None,
    })
}

pub(super) fn parse_texture_map(r: &mut Reader<'_>) -> Result<TextureMap, FormatError> {
    let id = ObjectId(r.u64()?);
    let material = ObjectId(r.u64()?);
    let k = r.bytes(8)?;
    let kind = crate::text::decode_cp1252(&k[..k.iter().position(|&b| b == 0).unwrap_or(8)]);
    let channel = r.u32()?;
    let texture_flags = r.u32()?;
    let file_size = r.u32()?;
    let texture = parse_texture_tail(r, file_size)?;
    Ok(TextureMap {
        id,
        material,
        kind,
        channel,
        texture_flags,
        texture,
    })
}

pub(super) fn parse_node(r: &mut Reader<'_>, sub: u32) -> Result<Node, FormatError> {
    let id = ObjectId(r.u64()?);
    let parent = ObjectId(r.u64()?);
    let mesh = ObjectId(r.u64()?);
    let flags = r.u8()?;
    let visible = r.u8()? != 0;
    let translation = r.vec3()?;
    let rotation = r.vec3()?;
    let count = r.u32()? as usize;
    let ids = r.array(count.max(1), 8)?;
    let materials = ids
        .chunks_exact(8)
        .take(count)
        .map(|c| {
            let mut a = [0u8; 8];
            a.copy_from_slice(c);
            ObjectId(u64::from_le_bytes(a))
        })
        .collect();
    let k = r.u32()? as usize;
    let vertex_colors = r
        .array(k, 4)?
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    let tail = r.rest();
    let kind = parse_node_tail(sub, tail);
    Ok(Node {
        id,
        sub,
        parent,
        mesh,
        flags,
        visible,
        translation,
        rotation,
        materials,
        vertex_colors,
        kind,
    })
}

/// Interprets the subtype tail; anything that does not fit exactly is kept raw.
pub(super) fn parse_node_tail(sub: u32, tail: &[u8]) -> NodeKind {
    let mut r = Reader::new(tail, 0);
    let parsed = match sub {
        100 if tail.is_empty() => Some(NodeKind::Plain),
        2 => (|| {
            let kind = r.u32().ok()?;
            let c = r.bytes(4).ok()?;
            let intensity = r.f32().ok()?;
            let range = if kind == 2 { Some(r.f32().ok()?) } else { None };
            Some(NodeKind::Light(Light {
                kind,
                color: [c[0], c[1], c[2], c[3]],
                intensity,
                range,
            }))
        })(),
        3 => (|| {
            r.u8().ok()?;
            let min = r.vec3().ok()?;
            let max = r.vec3().ok()?;
            r.u32().ok()?;
            Some(NodeKind::Room { min, max })
        })(),
        _ => None,
    };
    match parsed {
        Some(k) if r.is_empty() => k,
        _ => NodeKind::Other {
            tail: tail.to_vec(),
        },
    }
}

pub(super) fn parse_controller(r: &mut Reader<'_>, sub: u32) -> Result<Controller, FormatError> {
    Ok(Controller {
        id: ObjectId(r.u64()?),
        sub,
        target: ObjectId(r.u64()?),
        unknown16: r.u8()?,
        // Animation-track controllers (subtypes 0/4/5) end here: no name, no NUL.
        class: r.last_string(),
        data: Vec::new(),
    })
}
