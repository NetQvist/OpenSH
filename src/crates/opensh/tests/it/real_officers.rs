//! The officers' order menus of the three data sets' HUD layouts
//! (`documentation/ui/officer-orders.md`): every order entry reachable from an officer's
//! portrait does something in OpenSH (no "Not available" fallback), and the navigator's
//! search patterns load. `#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`
//! (relative roots against `src/`). Run with `python tools/test.py area officers`.

use std::collections::{HashMap, HashSet};

use opensh_formats::menu::{ItemKind, MenuLayout};
use opensh_hud::game_hud::{self, GameOp, HudOp};
use opensh_ui::hud::{HudCommand, Officer};
use opensh_vfs::Vfs;

fn vfs(var: &str) -> Option<Vfs> {
    let Some(root) = opensh_testkit::data_root(var) else {
        eprintln!("skipped: {var} not set");
        return None;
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

/// The career requests at sea reach the interface through the data's own buttons
/// (`documentation/game/hud.md`, "Requests from the radio room"): the radio man's report
/// menu sends contact and patrol reports in every set; its 2905 button is stock's "Report
/// contacts" and the packs' "Abandon"; GWX adds `&Request_New_grid`, and both packs bind
/// the request to the profile's fixed Shift+M (`[KEYS] Fixed`). The radio man's "Request"
/// button (2901) is hidden by the data in every set (`Color` alpha 0) and no item carries
/// the request strings 2910–2913 (air reconnaissance, air strike, supply, escort to base):
/// those requests have no button, and OpenSH adds none.
#[test]
#[ignore]
fn real_officers_career_requests_have_the_datas_buttons() {
    use opensh_campaign::career::requests::CareerSwitches;
    use opensh_campaign::world::WorldTexts;
    use opensh_hud::game_hud::PatrolRequest as R;
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(vfs) = vfs(var) else {
            continue;
        };
        let layout = MenuLayout::parse(
            &vfs.read("data/Menu/menu_1024_768.ini")
                .expect("the HUD layout"),
        );
        let requests: Vec<R> = officer_orders(&layout)
            .into_iter()
            .filter(|(o, _)| *o == Officer::Radio)
            .flat_map(|(officer, order)| {
                game_hud::ops(&HudCommand::OfficerOrder { officer, order })
            })
            .filter_map(|op| match op {
                HudOp::Game(GameOp::Request { request, .. }) => Some(request),
                _ => None,
            })
            .collect();
        let switches = CareerSwitches::from_texts(&WorldTexts::load(&vfs, "en"));
        let id = opensh_app::profile::detect(&vfs).id;
        let fixed = opensh_app::profile::ProfileSettings::built_in(id)
            .get("KEYS", "Fixed")
            .map(|r| r.value.to_string())
            .unwrap_or_default();
        for r in [R::ContactReport, R::StatusReport, R::AbandonShip] {
            assert!(requests.contains(&r), "{var}: {r:?} has a button");
        }
        // A new grid: a button (GWX) or the profile's fixed key (OAE); stock offers none.
        let grid_button = requests.contains(&R::NewGrid);
        let grid_key = fixed.contains("Request_New_grid");
        assert_eq!(
            switches.grid_change,
            grid_button || grid_key,
            "{var}: grid change offered {} / button {grid_button} / key {grid_key}",
            switches.grid_change
        );
        // The 2905 button abandons the boat only where the set has the lines.
        let label = layout
            .items
            .iter()
            .find(|it| it.tooltip_text == Some(2905))
            .and_then(|it| it.name.clone())
            .unwrap_or_default();
        println!(
            "{var}: requests {requests:?}, 2905 = {label:?}, abandon {}, grid change {} (button {grid_button}, key {grid_key})",
            switches.abandon_ship, switches.grid_change
        );
        // The hidden Request button and the requests without a button.
        let request = layout
            .items
            .iter()
            .find(|it| it.name.as_deref().map(str::trim) == Some("RO Request"))
            .unwrap_or_else(|| panic!("{var}: RO Request"));
        assert_eq!(
            request.color.map(|c| c.to_bytes()[3]),
            Some(0),
            "{var}: the data hides the Request button"
        );
        for s in 2910..=2913 {
            assert!(
                !layout
                    .items
                    .iter()
                    .any(|it| it.text == Some(s) || it.tooltip_text == Some(s)),
                "{var}: string {s} on an item"
            );
        }
    }
}
