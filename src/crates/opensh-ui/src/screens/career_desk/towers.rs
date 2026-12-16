use super::*;

/// A picture of the tower's file `data/Menu/cfg/game/conning_barracks_<tower>.cfg`: the
/// material, its crop and the place (positions y-up on the 768 canvas).
pub type TowerPicture = (String, [f32; 4], Rect);

pub(super) fn tower_file(vfs: &opensh_vfs::Vfs, tower: u32) -> Option<opensh_formats::ini::Ini> {
    use opensh_formats::ini::{Comments, Ini};
    let bytes = vfs
        .read(&format!("data/Menu/cfg/game/conning_barracks_{tower}.cfg"))
        .ok()?;
    Some(Ini::parse(&bytes, Comments::Inline))
}

/// The picture of section `s` keyed `Pos<k>`, `Mat<k> 0`, `Crop<k> 0` (`k` empty for the
/// tower's `[CT]`, the entry's number in a gun position's section).
pub(super) fn section_picture(s: &opensh_formats::ini::Section, k: &str) -> Option<TowerPicture> {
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
        Rect::new(pos[0], 768.0 - pos[1], pos[2], pos[3]),
    ))
}

/// The conning tower picture over the boat (`[CT]` of the tower's file).
pub(super) fn tower_picture(cx: &ScreenCtx<'_>, tower: u32) -> Option<TowerPicture> {
    tower_picture_in(&cx.ui.vfs, tower)
}

/// The conning tower picture of tower `tower` (`[CT]` of its file; the dockyard and the
/// crew screen draw it over the boat).
pub fn tower_picture_in(vfs: &opensh_vfs::Vfs, tower: u32) -> Option<TowerPicture> {
    section_picture(tower_file(vfs, tower)?.section("CT")?, "")
}

/// Where tower `tower`'s picture carries the emblem: `PozEmblem` of its file's `[CT]`
/// (x, y-up on the 768 canvas; read as the emblem's top-left corner like the files'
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
/// [`GUN_ITEMS`] (by name) the picture of the gun fitted on its position (`guns`: position
/// key, `[AMMO_TYPE]` index) in tower `tower`'s file, `None` for an empty position or a
/// gun the file does not draw.
pub fn gun_pictures(
    vfs: &opensh_vfs::Vfs,
    tower: Option<u32>,
    guns: &[(String, u32)],
) -> Vec<(&'static str, Option<TowerPicture>)> {
    let file = tower.and_then(|t| tower_file(vfs, t));
    GUN_ITEMS
        .iter()
        .map(|&(pos, name)| {
            let pic = file.as_ref().and_then(|f| {
                let gun = guns.iter().find(|(p, _)| p == pos)?.1;
                gun_picture(f, pos, gun)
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
) -> Option<TowerPicture> {
    let s = ini.section(pos)?;
    let n = s
        .get("Nb")
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(8);
    (0..n).find_map(|k| {
        let idx = s.get(&format!("GunIdx{k}"))?.trim().parse::<u32>().ok()?;
        (idx == gun)
            .then(|| section_picture(s, &k.to_string()))
            .flatten()
    })
}
