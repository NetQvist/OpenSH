//! The officers' order menus of the three data sets' HUD layouts
//! (`documentation/ui/officer-orders.md`): every order entry reachable from an officer's
//! portrait does something in OpenSH (no "Not available" fallback), and the navigator's
//! search patterns load. `#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`
//! (relative roots against `src/`). Run with `python tools/test.py area officers`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use opensh::game_hud::{self, GameOp, HudOp};
use opensh_formats::menu::{ItemKind, MenuLayout};
use opensh_ui::hud::{HudCommand, Officer};
use opensh_vfs::Vfs;

fn vfs(var: &str) -> Option<Vfs> {
    let Some(root) = std::env::var_os(var).map(PathBuf::from) else {
        eprintln!("skipped: {var} not set");
        return None;
    };
    let root = if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    };
    Some(Vfs::new([root]).expect("data root readable"))
}

/// Every order entry (`&Name`, layout name without `&`) under each officer's menu, by
/// following his category buttons (`&>Row`) to their rows, as the HUD binds them.
fn officer_orders(layout: &MenuLayout) -> Vec<(Officer, String)> {
    let name = |i: usize| layout.items[i].name.as_deref().unwrap_or("").trim();
    let mut children: HashMap<_, Vec<usize>> = HashMap::new();
    for (i, it) in layout.items.iter().enumerate() {
        if let Some(p) = it.parent {
            children.entry(p).or_default().push(i);
        }
    }
    let groups: HashMap<String, usize> = layout
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| it.kind == ItemKind::Group)
        .map(|(i, _)| (name(i).to_ascii_lowercase(), i))
        .collect();
    let mut out = Vec::new();
    for (i, it) in layout.items.iter().enumerate() {
        if it.kind != ItemKind::Button || !name(i).starts_with("&>") {
            continue;
        }
        let Some(officer) = Officer::from_button(name(i)) else {
            continue;
        };
        let root = name(i).trim_start_matches("&>").trim().to_ascii_lowercase();
        let mut stack: Vec<usize> = groups.get(&root).copied().into_iter().collect();
        let mut seen = HashSet::new();
        while let Some(g) = stack.pop() {
            if !seen.insert(g) {
                continue;
            }
            for &c in children.get(&layout.items[g].id).into_iter().flatten() {
                if layout.items[c].kind != ItemKind::Button {
                    continue;
                }
                let Some(rest) = name(c).strip_prefix('&') else {
                    continue;
                };
                match rest.strip_prefix('>') {
                    Some(row) => {
                        if let Some(&r) = groups.get(&row.trim().to_ascii_lowercase()) {
                            stack.push(r);
                        }
                    }
                    None => out.push((officer, rest.trim().to_string())),
                }
            }
        }
    }
    out
}

/// Entries the HUD gives a command of its own before they reach the officer orders
/// (`opensh_ui::hud` `order_command`) or that open a page.
const HUD_OWN: [&str; 7] = [
    "crash dive",
    "blow balast",
    "ce periscope depth",
    "periscope depth",
    "surface",
    "rig for silent running",
    "secure from silent running",
];

#[test]
#[ignore]
fn real_officers_every_menu_order_works() {
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(vfs) = vfs(var) else {
            continue;
        };
        let bytes = vfs
            .read("data/Menu/menu_1024_768.ini")
            .expect("the HUD layout");
        let orders = officer_orders(&MenuLayout::parse(&bytes));
        assert!(orders.len() > 60, "{var}: {} orders", orders.len());
        let officers: HashSet<Officer> = orders.iter().map(|(o, _)| *o).collect();
        assert_eq!(officers.len(), 6, "{var}: every officer has orders");
        let mut missing = Vec::new();
        for (officer, order) in &orders {
            let n = order.to_ascii_lowercase();
            if HUD_OWN.contains(&n.as_str()) {
                continue;
            }
            // `&X>Page y` opens a page (as the HUD's click does).
            let command = match order.split_once('>') {
                Some((_, page)) => HudCommand::OpenPage(page.trim().to_string()),
                None => HudCommand::OfficerOrder {
                    officer: *officer,
                    order: order.clone(),
                },
            };
            let ops = game_hud::ops(&command);
            if ops.is_empty() || matches!(ops[..], [HudOp::Game(GameOp::Unavailable(_))]) {
                missing.push(format!("{officer:?} {order}"));
            }
            // A keyed command must be one the key table implements.
            if let [HudOp::Game(GameOp::Command(c))] = ops[..] {
                assert!(opensh::keymap::implemented(c), "{var}: {c}");
            }
        }
        assert!(missing.is_empty(), "{var}: no function: {missing:?}");
        // The radio man's gramophone and the navigator's patterns are in every set.
        for o in ["Play", "Stop", "Next", "Prev"] {
            assert!(orders.contains(&(Officer::Radio, o.into())), "{var}: {o}");
        }
        assert_eq!(opensh::map::load_patterns(&vfs).len(), 3, "{var}");
        assert!(
            opensh::map::load_patterns(&vfs)
                .iter()
                .all(|p| p.len() >= 3),
            "{var}: patterns have waypoints"
        );
    }
}
