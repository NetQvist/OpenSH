//! Prints the campaign groups near a place at a date.
//!
//! ```text
//! cargo run --release -p opensh-campaign --example traffic -- \
//!     --data ../assets/stock --date 1941-06-01 --at 50N,20W --radius 500km
//! ```

use std::path::PathBuf;
use std::time::Instant;

use clap::Parser;
use opensh_campaign::{Area, Campaign, CampaignTime};
use opensh_core::coords::GeoPos;
use opensh_vfs::Vfs;

#[derive(Parser, Debug)]
#[command(about = "Campaign traffic near a place at a date")]
struct Args {
    /// Data root(s), later roots overlay earlier ones (default: `OPENSH_DATA`).
    #[arg(long)]
    data: Vec<PathBuf>,
    /// Date and optional time, `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM` (UTC).
    #[arg(long, default_value = "1941-06-01")]
    date: String,
    /// Centre as `<lat>N|S,<lon>E|W` (e.g. `50N,20W`) or signed degrees `50,-20`.
    #[arg(long, default_value = "50N,20W")]
    at: String,
    /// Radius with unit `km`, `nm` or `m` (map metres).
    #[arg(long, default_value = "500km")]
    radius: String,
    /// Seed of the campaign's random draws.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// List every unit of each group.
    #[arg(long)]
    units: bool,
}

fn coordinate(text: &str, pos: char, neg: char) -> Option<f64> {
    let t = text.trim();
    let last = t.chars().last()?.to_ascii_uppercase();
    if last == pos {
        t[..t.len() - 1].trim().parse().ok()
    } else if last == neg {
        t[..t.len() - 1].trim().parse::<f64>().ok().map(|v| -v)
    } else {
        t.parse().ok()
    }
}

fn parse_at(text: &str) -> Option<GeoPos> {
    let (lat, lon) = text.split_once(',')?;
    Some(GeoPos::new(
        coordinate(lon, 'E', 'W')?,
        coordinate(lat, 'N', 'S')?,
        0.0,
    ))
}

fn parse_radius(text: &str) -> Option<f64> {
    let t = text.trim().to_lowercase();
    for (suffix, scale) in [("km", 1000.0), ("nm", 1852.0), ("m", 1.0)] {
        if let Some(v) = t.strip_suffix(suffix) {
            return v.trim().parse::<f64>().ok().map(|v| v * scale);
        }
    }
    t.parse().ok()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let roots = if args.data.is_empty() {
        vec![PathBuf::from(
            std::env::var_os("OPENSH_DATA").ok_or("give --data or set OPENSH_DATA")?,
        )]
    } else {
        args.data.clone()
    };
    let t = CampaignTime::parse(&args.date).ok_or("bad --date")?;
    let centre = parse_at(&args.at).ok_or("bad --at")?;
    let radius = parse_radius(&args.radius).ok_or("bad --radius")?;
    let vfs = Vfs::new(roots)?;

    let started = Instant::now();
    let campaign = Campaign::load(&vfs)?;
    let loaded = started.elapsed();
    let started = Instant::now();
    let mut groups = campaign.spawns_in(t, &Area::around(centre, radius), args.seed);
    let queried = started.elapsed();
    groups.sort_by(|a, b| {
        let da = a.geo().great_circle_distance(centre, 6_371_000.0);
        let db = b.geo().great_circle_distance(centre, 6_371_000.0);
        da.total_cmp(&db)
    });

    let r = campaign.report();
    println!(
        "campaign: {} random templates, {} scripted, {} land, {} ordnance, {} roster classes (loaded in {:.2?})",
        r.random_groups, r.scripted_groups, r.land_groups, r.ordnance, r.roster_classes, loaded
    );
    println!(
        "{} within {:.0} km of {:.2}N {:.2}E at {t}: {} groups (query {:.2?})",
        args.at,
        radius / 1000.0,
        centre.lat,
        centre.lon,
        groups.len(),
        queried
    );
    for g in &groups {
        let geo = g.geo();
        let (ships, escorts) = g.count_escorts();
        println!(
            "{:<9} {:<32} {:>6.2}N {:>7.2}E  course {:>5.1}  {:>5.1} kn  {:?}  {} units ({} + {} escorts){}  since {}",
            format!("{:?}#{}", g.key.layer, g.key.index),
            g.name,
            geo.lat,
            geo.lon,
            g.course_deg,
            g.speed_kn,
            g.state,
            g.units.len(),
            ships,
            escorts,
            if g.unresolved_units > 0 {
                format!(", {} unresolved", g.unresolved_units)
            } else {
                String::new()
            },
            g.started,
        );
        if args.units {
            for u in &g.units {
                println!(
                    "      {:<30} {:<18} type {:>3} {:<12} side {} {}",
                    u.name,
                    u.class,
                    u.type_code,
                    u.origin,
                    u.side,
                    if u.escort { "escort" } else { "" }
                );
            }
        }
    }
    Ok(())
}
