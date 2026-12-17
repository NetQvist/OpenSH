use super::*;
use crate::tree::Canvas;

/// A picture of the tower's file `data/Menu/cfg/game/conning_barracks_<tower>.cfg`: the
/// material, its crop and the place (the files' positions are y-up on the page's canvas;
/// the place is top-down, flipped with that canvas's height).
pub type TowerPicture = (String, [f32; 4], Rect);

pub(super) fn tower_file(vfs: &opensh_vfs::Vfs, tower: u32) -> Option<opensh_formats::ini::Ini> {
    use opensh_formats::ini::{Comments, Ini};
    let bytes = vfs
        .read(&format!("data/Menu/cfg/game/conning_barracks_{tower}.cfg"))
        .ok()?;
    Some(Ini::parse(&bytes, Comments::Inline))
}

/// The picture of section `s` keyed `Pos<k>`, `Mat<k> 0`, `Crop<k> 0` (`k` empty for the
/// tower's `[CT]`, the entry's number in a gun position's section). `canvas_height` is the
/// height of the canvas of the page the picture belongs to (`Tree::canvas`).
pub(super) fn section_picture(
    s: &opensh_formats::ini::Section,
    k: &str,
    canvas_height: f32,
) -> Option<TowerPicture> {
    let nums = |key: &str| -> Option<Vec<f32>> {
        s.get(key)?
            .split(',')
            .map(|p| p.trim().parse::<f32>().ok())
            .collect()
    };
    let pos = nums(&format!("Pos{k}"))?;
    let crop = nums(&format!("Crop{k} 0"))?;
    let path = s.get(&format!("Mat{k} 0"))?.trim().to_string();
    if path.is_empty() || pos.len() < 4 || crop.len() < 4 {
        return None;
    }
    Some((
        path,
        [crop[0], crop[1], crop[2], crop[3]],
        Rect::new(pos[0], canvas_height - pos[1], pos[2], pos[3]),
    ))
}

/// The conning tower picture of tower `tower` (`[CT]` of its file; the dockyard and the
/// crew screen draw it over the boat).
/// Placed on the stock canvas; [`tower_picture_on`] takes the page's canvas height.
pub fn tower_picture_in(vfs: &opensh_vfs::Vfs, tower: u32) -> Option<TowerPicture> {
    tower_picture_on(vfs, tower, Canvas::STOCK.height)
}

/// [`tower_picture_in`] placed on a page whose canvas is `canvas_height` high.
pub fn tower_picture_on(
    vfs: &opensh_vfs::Vfs,
    tower: u32,
    canvas_height: f32,
) -> Option<TowerPicture> {
    section_picture(tower_file(vfs, tower)?.section("CT")?, "", canvas_height)
}

/// Where tower `tower`'s picture carries the emblem: `PozEmblem` of its file's `[CT]`
/// (x, y-up on the page's canvas; read as the emblem's top-left corner like the files'
/// `Pos`, Likely: it centres the emblem on the towers' pictures).
pub fn emblem_place(vfs: &opensh_vfs::Vfs, tower: u32) -> Option<(f32, f32)> {
    let file = tower_file(vfs, tower)?;
    let v = file.section("CT")?.get("PozEmblem")?;
    let (x, y) = v.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// Every picture the towers' files name (`conning_barracks_<i>.cfg` from 0 up to the
/// first missing), for preloading the pages that draw them.
pub fn tower_picture_paths(vfs: &opensh_vfs::Vfs) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tower in 0.. {
        let Some(ini) = tower_file(vfs, tower) else {
            break;
        };
        for e in ini.sections.iter().flat_map(|s| &s.entries) {
            let v = e.value.trim();
            if e.key.to_ascii_lowercase().starts_with("mat")
                && v.contains('.')
                && !out.iter().any(|p| p.eq_ignore_ascii_case(v))
            {
                out.push(v.to_string());
            }
        }
    }
    out
}

/// The pictures of the fitted guns over the boat in the dockyard: per gun item of
/// `GUN_ITEMS` (by name) the picture of the gun fitted on its position (`guns`: position
/// key, `[AMMO_TYPE]` index) in tower `tower`'s file, `None` for an empty position or a
/// gun the file does not draw.
/// Placed on the stock canvas; [`gun_pictures_on`] takes the page's canvas height.
pub fn gun_pictures(
    vfs: &opensh_vfs::Vfs,
    tower: Option<u32>,
    guns: &[(String, u32)],
) -> Vec<(&'static str, Option<TowerPicture>)> {
    gun_pictures_on(vfs, tower, guns, Canvas::STOCK.height)
}

/// [`gun_pictures`] placed on a page whose canvas is `canvas_height` high.
pub fn gun_pictures_on(
    vfs: &opensh_vfs::Vfs,
    tower: Option<u32>,
    guns: &[(String, u32)],
    canvas_height: f32,
) -> Vec<(&'static str, Option<TowerPicture>)> {
    let file = tower.and_then(|t| tower_file(vfs, t));
    GUN_ITEMS
        .iter()
        .map(|&(pos, name)| {
            let pic = file.as_ref().and_then(|f| {
                let gun = guns.iter().find(|(p, _)| p == pos)?.1;
                gun_picture(f, pos, gun, canvas_height)
            });
            (name, pic)
        })
        .collect()
}

/// The picture of gun `gun` (an `[AMMO_TYPE]` index) on position `pos` (`M01`..) of the
/// tower's file: the entry `k` of the position's section whose `GunIdx<k>` is the gun.
pub(super) fn gun_picture(
    ini: &opensh_formats::ini::Ini,
    pos: &str,
    gun: u32,
    canvas_height: f32,
) -> Option<TowerPicture> {
    let s = ini.section(pos)?;
    let n = s
        .get("Nb")
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(8);
    (0..n).find_map(|k| {
        let idx = s.get(&format!("GunIdx{k}"))?.trim().parse::<u32>().ok()?;
        (idx == gun)
            .then(|| section_picture(s, &k.to_string(), canvas_height))
            .flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::ini::{Comments, Ini};

    const FILE: &[u8] = b"[CT]\r\nPos=10,700,50,60\r\nCrop 0=0,0,1,1\r\nMat 0=t.tga\r\n\
        [M01]\r\nNb=1\r\nGunIdx0=3\r\nPos0=20,500,30,40\r\nCrop0 0=0,0,1,1\r\nMat0 0=g.tga\r\n";

    /// The y-up positions flip with the page's canvas height: stock 768 as before, a taller
    /// canvas (the packs' 1080) moves the picture down by the difference.
    #[test]
    fn flip_uses_the_canvas_height() {
        let ini = Ini::parse(FILE, Comments::Inline);
        let ct = ini.section("CT").unwrap();
        let stock = section_picture(ct, "", 768.0).unwrap().2;
        let tall = section_picture(ct, "", 1080.0).unwrap().2;
        assert_eq!(
            (stock.x, stock.y, stock.w, stock.h),
            (10.0, 68.0, 50.0, 60.0)
        );
        assert_eq!(tall.y, 380.0);
        assert_eq!(tall.x, stock.x);
        let gun = gun_picture(&ini, "M01", 3, 1080.0).unwrap().2;
        assert_eq!(gun.y, 580.0);
        assert!(gun_picture(&ini, "M01", 4, 1080.0).is_none());
    }
}
