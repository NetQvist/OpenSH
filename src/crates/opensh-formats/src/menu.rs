//! The 2D interface layout file and its string tables (`notes/formats/menu-ini/README.md`).
//!
//! The layout is an INI file (the shared dialect, [`crate::ini`]) with header sections
//! (`[Fonts]`, `[Settings]`, `[Main groups and pages]`) and one section per item. This module
//! keeps the file-level model: item ids, the stored `Pos` (y-up, parent-relative, see
//! [`Item::pos`]), materials with their `Crop`, fonts, string ids, colours and the raw keys.
//! Placing items on a screen is the job of `opensh-ui`.
//!
//! The parser is lenient like the data: keys are case-insensitive, `;` comments are
//! stripped, sections without `ItemID` are skipped (counted in [`MenuLayout::skipped`]),
//! items without `Pos` or `ParentID` are kept with `None`.

use std::collections::HashMap;

use crate::ini::{Comments, Ini, Section, parse_f64, parse_i64, split_list};
use crate::text::decode_cp1252;

/// A colour stored as `0xRRGGBBAA` (alpha in the least significant byte).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba(pub u32);

impl Rgba {
    /// Opaque white, the default tint.
    pub const WHITE: Rgba = Rgba(0xFFFF_FFFF);

    /// Parses `0xRRGGBBAA` as a plain number: short values are not padded, so `0xFF` is
    /// opaque black and `0x64` black at alpha 100 (dimming panels; `notes/formats/menu-ini/README.md`).
    pub fn parse(s: &str) -> Option<Rgba> {
        u32::try_from(parse_i64(s.trim())?).ok().map(Rgba)
    }

    /// The four channels as bytes `[r, g, b, a]` (sRGB, straight alpha).
    pub fn to_bytes(self) -> [u8; 4] {
        self.0.to_be_bytes()
    }
}

/// An item id: bits 31..24 page id, 23..16 group index, 15..0 item index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemId(pub u32);

impl ItemId {
    /// The page id (top byte).
    pub fn page(self) -> u8 {
        (self.0 >> 24) as u8
    }

    /// The group index inside the page.
    pub fn group(self) -> u8 {
        (self.0 >> 16) as u8
    }

    /// The item index inside the group.
    pub fn index(self) -> u16 {
        self.0 as u16
    }
}

impl std::fmt::Display for ItemId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "0x{:08X}", self.0)
    }
}

/// The item type (`Type=`); labels from the file's own comments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemKind {
    /// 1026 menu group: a container with a position.
    Group,
    /// 1027 menu page.
    Page,
    /// 1029 static text.
    StaticText,
    /// 1030 static bitmap.
    StaticBitmap,
    /// 1031 bitmap array: one of several bitmaps (states or values); also clickable images.
    BitmapArray,
    /// 1032 button.
    Button,
    /// 1033 check box.
    CheckBox,
    /// 1034 slider.
    Slider,
    /// 1035 edit box.
    EditBox,
    /// 1036 radio button.
    Radio,
    /// 1037 list box.
    ListBox,
    /// 1038 movie.
    Movie,
    /// 1039 progress bar.
    ProgressBar,
    /// 1040 scrolling text.
    ScrollText,
    /// 1041 horizontal list box.
    HorizListBox,
    /// 1043 animated scroll.
    AnimScroll,
    /// Any other number.
    Other(u32),
}

impl ItemKind {
    /// The kind for a `Type=` number.
    pub fn from_code(code: u32) -> ItemKind {
        match code {
            1026 => ItemKind::Group,
            1027 => ItemKind::Page,
            1029 => ItemKind::StaticText,
            1030 => ItemKind::StaticBitmap,
            1031 => ItemKind::BitmapArray,
            1032 => ItemKind::Button,
            1033 => ItemKind::CheckBox,
            1034 => ItemKind::Slider,
            1035 => ItemKind::EditBox,
            1036 => ItemKind::Radio,
            1037 => ItemKind::ListBox,
            1038 => ItemKind::Movie,
            1039 => ItemKind::ProgressBar,
            1040 => ItemKind::ScrollText,
            1041 => ItemKind::HorizListBox,
            1043 => ItemKind::AnimScroll,
            other => ItemKind::Other(other),
        }
    }
}

/// A stored `Pos=x,y,w,h`.
///
/// Coordinates are **y-up**: `y` is the item's *top* edge measured upwards from its parent's
/// top edge (for items directly under a page, from the bottom of the canvas, because a page
/// is `0,0,0,0`); the item extends `h` downwards from there. `x` is measured from the parent's
/// left edge. Confirmed from the bytes: full-canvas items are `0,768,1024,768` (stock) and
/// `0,1080,1920,1080` (mods), and the main-menu buttons stack with falling `y` in the
/// on-screen top-to-bottom order (`notes/formats/menu-ini/README.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pos {
    /// Left edge, relative to the parent's left edge.
    pub x: f32,
    /// Top edge, upwards from the parent's top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height (downwards from `y`).
    pub h: f32,
}

/// One material slot: an image (or movie) path and an optional crop rectangle.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    /// Path as written (`data/...` or `DATA\...`, any case; resolve through the VFS).
    pub path: String,
    /// `Crop` as fractions of the texture size `[u, v, w, h]`, origin top-left (Likely).
    pub crop: Option<[f32; 4]>,
}

/// One item section.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// The section name (file organisation only; ids are authoritative).
    pub section: String,
    /// `Name=` (not unique).
    pub name: Option<String>,
    /// `Type=` as a kind.
    pub kind: ItemKind,
    /// `ItemID=`.
    pub id: ItemId,
    /// `ParentID=` (`None` when the key is missing; `Some(ItemId(0))` for pages).
    pub parent: Option<ItemId>,
    /// `Pos=` (`None` when missing or malformed).
    pub pos: Option<Pos>,
    /// `Color=` tint.
    pub color: Option<Rgba>,
    /// Material slots `0..n` (`n` = the larger of `Materials=` and the highest `Mat` index
    /// + 1); unlisted slots are `None`.
    pub materials: Vec<Option<Material>>,
    /// `Display=` scaling mode (0 no stretch, 1 centred, 2 linear, 3 middle, 4 all
    /// directions, 5 linear and rotation; meanings Likely).
    pub display: Option<u32>,
    /// `MatFlags=` (Unknown bit field).
    pub mat_flags: Option<u32>,
    /// `TexFmt=` (Unknown).
    pub tex_fmt: Option<u32>,
    /// `Font=` font id (see [`MenuLayout::fonts`]).
    pub font: Option<u32>,
    /// `Text=` string id.
    pub text: Option<u32>,
    /// `TextFlags=` (alignment bits, see `notes/formats/menu-ini/README.md`).
    pub text_flags: Option<u32>,
    /// `TextPosFlags=`.
    pub text_pos_flags: Option<u32>,
    /// `TextOffsetY=`.
    pub text_offset_y: Option<f32>,
    /// `ToolTipText=` string id.
    pub tooltip_text: Option<u32>,
    /// `StatesColors=`: not selectable, selectable, selected, highlighted.
    pub states_colors: Option<[Rgba; 4]>,
    /// `TextID0..n` string ids (list rows), in index order.
    pub text_ids: Vec<u32>,
    /// `IdGroup=` exclusive group id.
    pub id_group: Option<i64>,
    /// `SelOne=`.
    pub sel_one: Option<bool>,
    /// `NeedFocus=`.
    pub need_focus: Option<bool>,
    /// `BmpState=`.
    pub bmp_state: Option<i64>,
    /// All keys with their effective values, in first-appearance order.
    pub keys: Vec<(String, String)>,
}

impl Item {
    /// The value of any key (case-insensitive).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.keys
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }
}

/// One `[Fonts]` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontRef {
    /// The font id items use in `Font=`.
    pub id: u32,
    /// Path of the font image (`.tga`); the glyph table is the same stem with `.off`.
    pub path: String,
}

impl FontRef {
    /// Path of the glyph table (`.off`) next to the image.
    pub fn table_path(&self) -> String {
        match self.path.rfind('.') {
            Some(i) => format!("{}.off", &self.path[..i]),
            None => format!("{}.off", self.path),
        }
    }
}

/// One `[Main groups and pages]` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageEntry {
    /// Running number `n` of the entry.
    pub index: u32,
    /// The page id (top byte of its items' ids).
    pub page: u8,
    /// The name after `;` (trimmed).
    pub name: String,
}

/// The whole layout file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuLayout {
    /// `[Fonts]` entries in file order.
    pub fonts: Vec<FontRef>,
    /// `[Settings] SlidingSpeed` (pixels per second).
    pub sliding_speed: Option<f64>,
    /// `[Settings] CmdStatesColors`: default state tints.
    pub cmd_states_colors: Option<[Rgba; 4]>,
    /// `[Main groups and pages]` in file order.
    pub pages: Vec<PageEntry>,
    /// Item sections in file order.
    pub items: Vec<Item>,
    /// Sections that look like items but have no parseable `ItemID` (skipped).
    pub skipped: Vec<String>,
}

impl MenuLayout {
    /// Parses the layout file (cp1252 bytes). Never fails: unusable sections are skipped.
    pub fn parse(bytes: &[u8]) -> MenuLayout {
        let text = decode_cp1252(bytes);
        let ini = Ini::parse_str(&text, Comments::Inline);
        let mut out = MenuLayout {
            pages: scan_pages(&text),
            ..MenuLayout::default()
        };
        for section in &ini.sections {
            let name = section.name.as_str();
            if name.eq_ignore_ascii_case("Fonts") {
                out.fonts = parse_fonts(section);
            } else if name.eq_ignore_ascii_case("Settings") {
                out.sliding_speed = section.get_f64("SlidingSpeed");
                out.cmd_states_colors = section.get("CmdStatesColors").and_then(parse_colors4);
            } else if section.get("Type").is_some() || section.get("ItemID").is_some() {
                match parse_item(section) {
                    Some(item) => out.items.push(item),
                    None => out.skipped.push(section.name.clone()),
                }
            }
        }
        out
    }

    /// The font path for a font id.
    pub fn font(&self, id: u32) -> Option<&FontRef> {
        self.fonts.iter().find(|f| f.id == id)
    }

    /// Index of every item by id (the first item wins for a repeated id).
    pub fn index_by_id(&self) -> HashMap<ItemId, usize> {
        let mut map = HashMap::with_capacity(self.items.len());
        for (i, item) in self.items.iter().enumerate() {
            map.entry(item.id).or_insert(i);
        }
        map
    }
}

/// A non-negative integer (decimal or `0x` hex); text after a `;` is ignored (string ids
/// keep their `;` because `Text` values are exempt from comment stripping).
fn parse_u32(s: &str) -> Option<u32> {
    let head = s.split(';').next().unwrap_or(s);
    parse_i64(head).and_then(|v| u32::try_from(v).ok())
}

fn parse_colors4(s: &str) -> Option<[Rgba; 4]> {
    let list = split_list(s);
    if list.len() < 4 {
        return None;
    }
    Some([
        Rgba::parse(list[0])?,
        Rgba::parse(list[1])?,
        Rgba::parse(list[2])?,
        Rgba::parse(list[3])?,
    ])
}

fn parse_fonts(section: &Section) -> Vec<FontRef> {
    section
        .pairs()
        .into_iter()
        .filter_map(|(k, v)| {
            let id = k
                .get(..4)
                .filter(|p| p.eq_ignore_ascii_case("font"))
                .and_then(|_| k[4..].trim().parse::<u32>().ok())?;
            (!v.is_empty()).then(|| FontRef {
                id,
                path: v.to_string(),
            })
        })
        .collect()
}

/// Reads `[Main groups and pages]` from the raw text: the page name sits after `;`, which
/// the INI dialect strips as a comment.
fn scan_pages(text: &str) -> Vec<PageEntry> {
    let mut out = Vec::new();
    let mut inside = false;
    for raw in text.split('\n') {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix('[') {
            inside = rest
                .split(']')
                .next()
                .is_some_and(|n| n.trim().eq_ignore_ascii_case("Main groups and pages"));
            continue;
        }
        if !inside {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Ok(index) = key.trim().parse::<u32>() else {
            continue;
        };
        let (hex, name) = value.split_once(';').unwrap_or((value, ""));
        if let Ok(page) = u8::from_str_radix(hex.trim(), 16) {
            out.push(PageEntry {
                index,
                page,
                name: name.trim().to_string(),
            });
        }
    }
    out
}

fn parse_pos(s: &str) -> Option<Pos> {
    let list = split_list(s);
    if list.len() < 4 {
        return None;
    }
    let n = |i: usize| parse_f64(list[i]).map(|v| v as f32);
    Some(Pos {
        x: n(0)?,
        y: n(1)?,
        w: n(2)?,
        h: n(3)?,
    })
}

/// Splits `Mat 3` / `Crop 3` style keys into the prefix check and the index.
fn indexed_key(key: &str, prefix: &str) -> Option<usize> {
    let head = key.get(..prefix.len())?;
    if !head.eq_ignore_ascii_case(prefix) {
        return None;
    }
    key[prefix.len()..].trim().parse().ok()
}

fn parse_item(section: &Section) -> Option<Item> {
    let id = ItemId(section.get("ItemID").and_then(parse_u32)?);
    let kind = section
        .get("Type")
        .and_then(parse_u32)
        .map_or(ItemKind::Other(0), ItemKind::from_code);
    let keys: Vec<(String, String)> = section
        .pairs()
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();

    let mut mats: Vec<(usize, String)> = Vec::new();
    let mut crops: Vec<(usize, [f32; 4])> = Vec::new();
    let mut text_ids: Vec<(usize, u32)> = Vec::new();
    for (k, v) in &keys {
        if let Some(i) = indexed_key(k, "Mat ") {
            if !v.is_empty() {
                mats.push((i, v.clone()));
            }
        } else if let Some(i) = indexed_key(k, "Crop ") {
            let list = split_list(v);
            let f: Vec<f32> = list
                .iter()
                .filter_map(|s| parse_f64(s).map(|x| x as f32))
                .collect();
            if f.len() == 4 {
                crops.push((i, [f[0], f[1], f[2], f[3]]));
            }
        } else if let Some(i) = indexed_key(k, "TextID")
            && let Some(id) = parse_u32(v)
        {
            text_ids.push((i, id));
        }
    }
    let declared = section
        .get("Materials")
        .and_then(parse_u32)
        .map_or(0, |n| n.min(1024) as usize);
    let highest = mats.iter().map(|(i, _)| i + 1).max().unwrap_or(0);
    let mut materials: Vec<Option<Material>> = vec![None; declared.max(highest).min(1024)];
    for (i, path) in mats {
        if let Some(slot) = materials.get_mut(i) {
            let crop = crops.iter().find(|(c, _)| *c == i).map(|(_, r)| *r);
            *slot = Some(Material { path, crop });
        }
    }
    text_ids.sort_by_key(|(i, _)| *i);

    let num = |key: &str| section.get(key).and_then(parse_u32);
    Some(Item {
        section: section.name.clone(),
        name: section
            .get("Name")
            .map(str::to_string)
            .filter(|s| !s.is_empty()),
        kind,
        id,
        parent: section.get("ParentID").and_then(parse_u32).map(ItemId),
        pos: section.get("Pos").and_then(parse_pos),
        color: section.get("Color").and_then(Rgba::parse),
        materials,
        display: num("Display"),
        mat_flags: num("MatFlags"),
        tex_fmt: num("TexFmt"),
        font: num("Font"),
        text: num("Text"),
        text_flags: num("TextFlags"),
        text_pos_flags: num("TextPosFlags"),
        text_offset_y: section.get_f64("TextOffsetY").map(|v| v as f32),
        tooltip_text: num("ToolTipText"),
        states_colors: section.get("StatesColors").and_then(parse_colors4),
        text_ids: text_ids.into_iter().map(|(_, id)| id).collect(),
        id_group: section.get_i64("IdGroup"),
        sel_one: section.get_bool("SelOne"),
        need_focus: section.get_bool("NeedFocus"),
        bmp_state: section.get_i64("BmpState"),
        keys,
    })
}

/// A string table `data/Menu/<lang>_menu.txt`: `[STRINGS]` with `<id>=<text>` lines. A `;`
/// inside a value is data; only whole-line `;` comments exist.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StringTable {
    strings: HashMap<u32, String>,
}

impl StringTable {
    /// Parses a string table (cp1252 bytes). Non-numeric keys (e.g. the size key),
    /// section headers and whole-line `;` comments are ignored. Values are kept verbatim
    /// (only the line break is removed): trailing blanks are data, e.g. right-aligned
    /// titles end short of their box (observed). A repeated id keeps the last text.
    pub fn parse(bytes: &[u8]) -> StringTable {
        let text = decode_cp1252(bytes);
        let mut strings = HashMap::new();
        for raw in text.split('\n') {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            let head = line.trim_start();
            if head.starts_with(';') || head.starts_with('[') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=')
                && let Ok(id) = key.trim().parse::<u32>()
            {
                strings.insert(id, value.to_string());
            }
        }
        StringTable { strings }
    }

    /// The text for an id.
    pub fn get(&self, id: u32) -> Option<&str> {
        self.strings.get(&id).map(String::as_str)
    }

    /// Number of strings.
    pub fn len(&self) -> usize {
        self.strings.len()
    }

    /// True if the table has no strings.
    pub fn is_empty(&self) -> bool {
        self.strings.is_empty()
    }

    /// Adds the strings of `other` whose ids this table lacks (a fallback table).
    pub fn fill_from(&mut self, other: &StringTable) {
        for (id, text) in &other.strings {
            self.strings.entry(*id).or_insert_with(|| text.clone());
        }
    }

    /// The ids of the table (any order).
    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.strings.keys().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\r\n[Menu Editor]\r\nSaved=Yes\r\n\r\n\
        [Fonts]\r\nFonts=4\r\nFont0=DATA/Menu/Fonts/A.tga\r\nFont3=DATA/Menu/Fonts/B.tga\r\n\r\n\
        [Settings]\r\nSlidingSpeed=200;pixels per second\r\n\
        CmdStatesColors=0x111111FF,0x222222FF,0x333333FF,0x444444FF; labels\r\n\r\n\
        [Main groups and pages]\r\nGroupsNo=2\r\n1=0A;Page one \r\n2=F0;Page two\r\n\r\n\
        [G0A I1]\r\nName=Page one\r\nType=1027;Menu page\r\nItemID=0xA000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\r\n\
        [G0A I2]\r\nType=1031;Stat bmp array\r\nItemID=0xA010002\r\nParentID=0xA000000\r\n\
        Pos=3,-24,44.5,44\r\nMaterials=3\r\nDisplay=2;Linear\r\nmat 0=data/menu/x.tga\r\n\
        Crop 0=0,0,0.25,0.5\r\nMat 2=DATA\\Menu\\y.tga\r\n;Mat 1=data/hidden.tga\r\n\
        MatFLags=0x1\r\nIDGroup=3\r\nSelOne=true\r\nFont=;14\r\nText=12;x\r\n\
        StatesColors=0x8B8989FF, 0xEBCF99FF, 0xDD5800FF, 0x255CFF\r\nTextID1=5\r\nTextID0=4\r\n\r\n\
        [G0A I3]\r\nName=Stub\r\nType=1030 \r\nItemID=0xA010003\r\n\r\n\
        [G0A I4]\r\nName=No id\r\nType=1030\r\n";

    #[test]
    fn parses_header_sections() {
        let m = MenuLayout::parse(SAMPLE.as_bytes());
        assert_eq!(m.fonts.len(), 2);
        assert_eq!(m.font(3).unwrap().path, "DATA/Menu/Fonts/B.tga");
        assert_eq!(m.font(3).unwrap().table_path(), "DATA/Menu/Fonts/B.off");
        assert_eq!(m.sliding_speed, Some(200.0));
        assert_eq!(m.cmd_states_colors.unwrap()[3], Rgba(0x444444FF));
        assert_eq!(m.pages.len(), 2);
        assert_eq!(m.pages[0].page, 0x0A);
        assert_eq!(m.pages[0].name, "Page one");
        assert_eq!(m.pages[1].page, 0xF0);
    }

    #[test]
    fn parses_items_tolerantly() {
        let m = MenuLayout::parse(SAMPLE.as_bytes());
        assert_eq!(m.items.len(), 3);
        assert_eq!(m.skipped, vec!["G0A I4".to_string()]);
        let page = &m.items[0];
        assert_eq!(page.kind, ItemKind::Page);
        assert_eq!(page.parent, Some(ItemId(0)));
        let it = &m.items[1];
        assert_eq!(it.kind, ItemKind::BitmapArray);
        assert_eq!(it.id.page(), 0x0A);
        assert_eq!(it.id.group(), 1);
        assert_eq!(it.id.index(), 2);
        assert_eq!(it.parent, Some(ItemId(0x0A00_0000)));
        let p = it.pos.unwrap();
        assert_eq!((p.x, p.y, p.w, p.h), (3.0, -24.0, 44.5, 44.0));
        assert_eq!(it.materials.len(), 3);
        let m0 = it.materials[0].as_ref().unwrap();
        assert_eq!(m0.path, "data/menu/x.tga");
        assert_eq!(m0.crop, Some([0.0, 0.0, 0.25, 0.5]));
        assert!(it.materials[1].is_none(), "commented-out slot stays empty");
        assert_eq!(it.materials[2].as_ref().unwrap().crop, None);
        assert_eq!(it.mat_flags, Some(1));
        assert_eq!(it.display, Some(2));
        assert_eq!(it.id_group, Some(3));
        assert_eq!(it.sel_one, Some(true));
        assert_eq!(it.font, None, "`Font=;14` means no value");
        assert_eq!(it.text, Some(12));
        let sc = it.states_colors.unwrap();
        assert_eq!(sc[0], Rgba(0x8B8989FF));
        assert_eq!(sc[3], Rgba(0x0025_5CFF), "short colours are plain numbers");
        assert_eq!(it.text_ids, vec![4, 5]);
        let stub = &m.items[2];
        assert_eq!(stub.kind, ItemKind::StaticBitmap);
        assert_eq!(stub.parent, None);
        assert_eq!(stub.pos, None);
        assert_eq!(m.index_by_id()[&ItemId(0x0A01_0003)], 2);
    }

    #[test]
    fn colours_and_strings() {
        assert_eq!(
            Rgba::parse("0xE26522FF").unwrap().to_bytes(),
            [0xE2, 0x65, 0x22, 0xFF]
        );
        assert_eq!(Rgba::parse("0xFF").unwrap().to_bytes(), [0, 0, 0, 255]);
        assert_eq!(Rgba::parse("zz"), None);
        let t = StringTable::parse(
            b"[STRINGS]\r\nMaxStrings=10\r\n; page\r\n1=GO|ON; really\r\n2=\r\n3=MENU  \n",
        );
        assert_eq!(t.len(), 3);
        assert_eq!(t.get(3), Some("MENU  "));
        assert_eq!(t.get(1), Some("GO|ON; really"));
        assert_eq!(t.get(2), Some(""));
        assert_eq!(t.get(4), None);
    }
}
