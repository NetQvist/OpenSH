//! Reports from the boat's state rather than from events: ordered depth reached, tubes
//! reloaded, silent running, flooding, depth, supplies, the contacts held, and the
//! chief engineer's answers.

use super::*;

/// Fill of a room from which "heavy flooding" is called (twoteam/behaviour_spec_two_team.md
/// 6.14 (A), corrected: from 35 %; no data key holds it).
pub(super) const FLOODING_HEAVY: f64 = 0.35;
/// Fill of a room from which "critical flooding" is called (6.14 (A): from 60 %).
pub(super) const FLOODING_CRITICAL: f64 = 0.6;

/// The flooding call of a room by its fill (0: "flooding" as soon as it holds any water,
/// 1: heavy, 2: critical; strings 592..594, twoteam/behaviour_spec_two_team.md 6.14 (A));
/// `None` while it is dry (a leak with no water in yet calls nothing).
pub(super) fn flooding_line(fill: f64, _leaking: bool) -> Option<u8> {
    if fill <= 0.0 {
        return None;
    }
    Some(if fill >= FLOODING_CRITICAL {
        2
    } else if fill >= FLOODING_HEAVY {
        1
    } else {
        0
    })
}

impl EventLog {
    /// A man of the crew newly wounded or killed (more men hurt than at the last look):
    /// the call for the medic, then "Men down on the deck!" (the weapons officer's file's
    /// messages 7 and 6). Both are called together, e.g. after the boat ran
    /// aground with many men hurt; calling them
    /// with each new casualty, not again within a minute, is *ours*. The first look only
    /// counts (a mission loaded with men hurt says nothing).
    fn observe_casualties(&mut self, p: &opensh_sim::snapshot::PlayerView, tick: Tick) {
        let Some(crew) = p.crew.as_ref() else {
            return;
        };
        let hurt = crew
            .members
            .iter()
            .filter(|m| m.health != opensh_sim::crew::Health::Healthy)
            .count();
        if self
            .casualties
            .replace(hurt)
            .is_some_and(|before| hurt > before)
        {
            self.report(tick, Report::Medic);
            self.report(tick, Report::MenDown);
        }
    }

    /// No orders seen yet (the first [`observe`](Self::observe) only sets the baseline).
    pub fn needs_baseline(&self) -> bool {
        self.seen.is_none()
    }

    /// Compares the player's orders in `snapshot` with the last seen: an ordered depth
    /// reached is reported. The crew's echo of an order comes only from the simulation's
    /// `OrderAcknowledged` (the snapshot shows an order at once, the crew answers seconds
    /// later; echoing both said the first order twice). Call it with every snapshot (or at
    /// least once per second and right after orders).
    pub fn observe(&mut self, snapshot: &Snapshot) {
        // The visibility of the simulation's weather now (the HUD's visibility report).
        if let Some(w) = &snapshot.weather {
            self.visibility = Some(w.visibility_m);
        }
        self.observe_held(snapshot);
        let Some(p) = snapshot.player.as_ref() else {
            return;
        };
        self.observe_casualties(p, snapshot.tick);
        let now = Seen {
            telegraph: p.telegraph,
            course: p.ordered_course,
            depth: p.ordered_depth,
        };
        let keel = p.keel_depth;
        let last_keel = self.last_keel.replace(keel);
        let Some(before) = self.seen.replace(now) else {
            return;
        };
        let tick = snapshot.tick;
        let ordered = (now.depth - before.depth).abs() > ORDER_EPSILON;
        // An ordered depth where the boat already is: "maintain depth" is answered with the
        // depth; the sim's initial "hold" (no depth ordered before) is no order.
        if ordered
            && (keel - now.depth).abs() <= DEPTH_TOLERANCE
            && before.depth > ORDER_EPSILON
            && now.depth > ORDER_EPSILON
        {
            self.pending_depth = None;
            self.report(tick, Report::CurrentDepth(keel.max(0.0).round() as u32));
        } else if ordered && (keel - now.depth).abs() > DEPTH_TOLERANCE {
            self.pending_depth = (now.depth > ORDER_EPSILON).then_some(now.depth);
        }
        if let Some(d) = self.pending_depth {
            if (keel - d).abs() <= DEPTH_TOLERANCE {
                self.pending_depth = None;
                self.report(tick, Report::CurrentDepth(keel.max(0.0).round() as u32));
            } else if let Some(mark) = last_keel.and_then(|k| depth_mark(k, keel)) {
                // On the way down or up the depth is called every 10 m (observed:
                // the depth-reached line at 10 / 20 / 30 m as the gauge passes them).
                self.report(tick, Report::CurrentDepth(mark));
            }
        }
        self.observe_status(snapshot);
    }

    /// Whether a new "Ship spotted" of `target` is reported as smoke on the horizon
    /// ([`SmokeRule`]; twoteam/crew_reports_spec_two_team.md 10.1 (A)): the packs' rule,
    /// by day (the packs' documents), the boat surfaced, clear weather or light fog, some
    /// group of enemy warships or merchants of at least the lowest convoy class anywhere in
    /// the contact plot (the new ship's group or another, a group known by radio too:
    /// [`EventLog::set_radio_groups`]), the last smoke report long enough ago.
    pub(super) fn smoke_due(&self, snapshot: &Snapshot, target: UnitId) -> bool {
        let Some(rule) = self.rules.smoke else {
            return false;
        };
        if self
            .smoke_last
            .is_some_and(|t| snapshot.tick.seconds() - t < rule.interval)
        {
            return false;
        }
        let Some(p) = snapshot.player.as_ref() else {
            return false;
        };
        let clear = match &snapshot.weather {
            Some(w) => opensh_sim::weather::levels_of(&w.conditions).fog <= SMOKE_FOG_LEVEL,
            None => self.visibility.is_none_or(|v| v >= SMOKE_VISIBILITY),
        };
        if self.night || !p.surfaced || !clear || !is_enemy(snapshot, target) {
            return false;
        }
        let need = rule.group.max(1);
        if self.radio_groups.iter().any(|&n| n >= need) {
            return true;
        }
        // Every group of the plot counts: the group of each ship the senses hold (and of the
        // new one), not only that of the ship just spotted.
        let ships: Vec<&UnitView> = snapshot
            .units
            .iter()
            .filter(|u| u.alive && u.kind == UnitKind::Ship && is_enemy(snapshot, u.id))
            .filter(|u| matches!(u.category, ShipCategory::Warship | ShipCategory::Merchant))
            .collect();
        ships
            .iter()
            .filter(|u| u.id == target || self.held.contains(&u.id))
            .any(|u| group_size(&ships, u) >= need)
    }

    /// Notes which units the boat's senses hold now (lookouts, radar, hydrophone); the
    /// set of the look before is what [`EventLog::extend`] compares new contacts with.
    fn observe_held(&mut self, snapshot: &Snapshot) {
        let mut now: std::collections::HashSet<UnitId> =
            snapshot.contacts.iter().map(|c| c.target).collect();
        if let Some(p) = snapshot.player.as_ref() {
            now.extend(p.sound_contacts.iter().map(|c| c.target));
            if let Some(r) = &p.radar {
                now.extend(r.contacts.iter().map(|c| c.target));
            }
        }
        self.held_before = std::mem::replace(&mut self.held, now);
    }

    /// Reports from the boat's state rather than from events: tubes reloaded, silent
    /// running rigged or secured, the worst flooding, nearing and passing crush depth, the
    /// battery running down, a refused crew order.
    fn observe_status(&mut self, snapshot: &Snapshot) {
        let Some(p) = snapshot.player.as_ref() else {
            return;
        };
        let tick = snapshot.tick;
        let mut reports = Vec::new();
        let reloading: Vec<bool> = p.tubes.iter().map(|t| t.reload_seconds > 0.0).collect();
        for (t, now) in p.tubes.iter().zip(&reloading) {
            let before = self.reloading.get(usize::from(t.index)).copied();
            if before == Some(true) && !now && t.loaded.is_some() {
                reports.push(Report::TubeReady(t.index));
            }
        }
        self.reloading = reloading;
        // The packs' deck-reload lines, only where the data set has the strings.
        let deck = (p.stores.transfer.is_some(), p.stores.securing > 0.0);
        let before = std::mem::replace(&mut self.deck_work, deck);
        let on_deck = p
            .stores
            .fore_external
            .iter()
            .chain(&p.stores.aft_external)
            .filter(|t| t.is_some())
            .count();
        let brought_down = on_deck < std::mem::replace(&mut self.deck_torpedoes, on_deck);
        if self.messages.has(id::DECK_RELOADING) {
            if !before.0 && deck.0 {
                reports.push(Report::DeckWork(DeckWork::Reloading));
            } else if before.0 && !deck.0 && !deck.1 && !before.1 && brought_down {
                reports.push(Report::DeckWork(DeckWork::Reloaded));
            }
            if before.1 && !deck.1 {
                reports.push(Report::DeckWork(DeckWork::CanDive));
            }
        }
        // The packs' storm rule: the sea holding the tube work (4827) and the work going on
        // again (4826), once per change, only where the set has the line.
        let held = p.stores.reload_held_by_sea;
        if let Some(before) = self.reload_held.replace(held)
            && before != held
        {
            let working =
                p.stores.tube_work.iter().any(Option::is_some) || !p.stores.restows.is_empty();
            if held || working {
                reports.extend(self.pack(crate::speech::PackLine::StormReload { held }));
            }
        }
        if let Some(before) = self.silent.replace(p.silent_running)
            && before != p.silent_running
        {
            reports.push(if p.silent_running {
                Report::RigSilent
            } else {
                Report::SecureSilent
            });
        }
        // Each room's flooding call once per band (592 / 593 / 594, for every room): a band's
        // call is made on entering it unless made already; entering a band clears the calls
        // of the bands below it, and an empty room clears all three, so a level that falls
        // back into a lower band and rises again is called again
        // (twoteam/behaviour_spec_two_team.md 6.14 (A)).
        self.flooding.resize(p.compartments.len(), 0);
        for (said, c) in self.flooding.iter_mut().zip(&p.compartments) {
            match flooding_line(c.flooding, c.leaking) {
                None => *said = 0,
                Some(l) => {
                    let bit = 1u8 << l;
                    if *said & bit == 0 {
                        reports.push(Report::Flooding(l));
                    }
                    *said = (*said | bit) & !(bit - 1);
                }
            }
        }
        if let Some(crush) = p.crush_depth.filter(|c| *c > 0.0) {
            let deep = p.keel_depth >= crush * CRITICAL_DEPTH_SHARE;
            if deep && !self.deep_warned {
                reports.push(Report::CriticalDepth);
            }
            // Hysteresis: warn again only after coming 10 % shallower.
            if deep {
                self.deep_warned = true;
            } else if p.keel_depth < crush * (CRITICAL_DEPTH_SHARE - 0.1) {
                self.deep_warned = false;
            }
            let too_deep = p.keel_depth >= crush;
            if too_deep && !self.too_deep_warned {
                reports.push(Report::TooDeep);
            }
            if too_deep {
                self.too_deep_warned = true;
            } else if p.keel_depth < crush * 0.95 {
                self.too_deep_warned = false;
            }
        }
        // Little water under a submerged boat: the navigator says how much (once until
        // there is more again).
        if let Some(d) = p.depth_under_keel.filter(|_| !p.surfaced) {
            if d < KEEL_WARNING && !self.keel_warned {
                reports.push(Report::DepthUnderKeel(d.max(0.0).round() as u32));
                self.keel_warned = true;
            } else if d > KEEL_WARNING * 1.5 {
                self.keel_warned = false;
            }
        }
        self.observe_battery(p.battery, &mut reports);
        if let Some(s) = p.supplies {
            self.observe_supplies(&s, &mut reports);
        }
        let refusal = p.crew.as_ref().and_then(|c| c.refusal);
        if refusal != self.refusal
            && let Some(r) = refusal
        {
            reports.push(Report::Refusal(r));
        }
        self.refusal = refusal;
        for r in reports {
            self.report(tick, r);
        }
    }

    /// Battery steps passed downwards (and empty).
    fn observe_battery(&mut self, charge: f64, reports: &mut Vec<Report>) {
        if let Some((step, percent)) = passed_step(&mut self.battery_warned, charge, &BATTERY_STEPS)
        {
            reports.push(if step == 0 {
                Report::BatteryEmpty
            } else {
                Report::BatteryLow(percent)
            });
        }
    }

    /// Fuel, HP-air and breathing-air steps passed downwards (and empty).
    fn observe_supplies(&mut self, s: &SuppliesView, reports: &mut Vec<Report>) {
        if let Some((step, percent)) = passed_step(&mut self.fuel_warned, s.fuel, &SUPPLY_STEPS) {
            reports.push(if step == 0 {
                Report::FuelEmpty
            } else {
                Report::Fuel {
                    percent,
                    range_nm: None,
                }
            });
        }
        if let Some((step, percent)) =
            passed_step(&mut self.air_warned, s.compressed_air, &SUPPLY_STEPS)
        {
            reports.push(if step == 0 {
                Report::AirEmpty
            } else {
                Report::AirLow(percent)
            });
        }
        if let Some((step, percent)) =
            passed_step(&mut self.oxygen_warned, s.oxygen_reserve, &SUPPLY_STEPS)
        {
            reports.push(if step == 0 {
                Report::OxygenOut
            } else {
                Report::OxygenLow(percent)
            });
        }
        if let AirModel::Oxygen { .. } = s.model {
            self.observe_oxygen(s.atmosphere.oxygen, reports);
        }
    }

    /// The packs' oxygen model: the chief reports the shown value, the oxygen rounded to
    /// the nearest whole percent as the data's `%02.0f` line prints it (half to even), each
    /// time it falls; and the return to normal once it is back at a full 21 % after venting.
    /// Rising, he says nothing until it is back to normal. The limit (17.5 %, where the
    /// bottles take over) is said when the bottles open (`SimEventKind::BottlesOpened`,
    /// [`EventLog::reports_of`]), once per opening; here it is only noted as said.
    pub(super) fn observe_oxygen(&mut self, oxygen: f64, reports: &mut Vec<Report>) {
        use opensh_sim::supplies::atmosphere::{O2_BOTTLED, O2_NORMAL};
        const EPS: f64 = 1e-6;
        let normal = O2_NORMAL as u32;
        let limit = O2_BOTTLED as u32;
        // Above the limit the value never shows 17 before the bottles take over; at and
        // below it, it falls on by whole percents once they are empty.
        let shown = oxygen.round_ties_even().max(0.0) as u32;
        let now = if oxygen > O2_BOTTLED + EPS {
            shown.max(limit + 1)
        } else {
            shown.min(limit)
        };
        let full = oxygen >= O2_NORMAL - EPS;
        let Some(said) = self.oxygen_percent else {
            self.oxygen_percent = Some(if full { normal } else { now.min(normal - 1) });
            return;
        };
        if now < said {
            if now != limit {
                reports.push(Report::OxygenPercent(now));
            }
            self.oxygen_percent = Some(now);
        } else if full && said < normal {
            reports.push(Report::OxygenNormal);
            self.oxygen_percent = Some(normal);
        } else if now > said {
            // Rising but not yet full: remember the value below normal, so a later fall is
            // reported from there and the return to 21 % still is.
            self.oxygen_percent = Some(now.min(normal - 1));
        }
    }

    /// The chief engineer's answer when the captain asks about a supply (the chief's
    /// "Reports" menu): fuel with the range at the current speed, the breathing air or the
    /// HP air. Nothing without a player boat or supplies.
    pub fn engineer_report(&mut self, snapshot: &Snapshot, ask: SupplyReport) {
        let Some(s) = snapshot.player.as_ref().and_then(|p| p.supplies) else {
            return;
        };
        let percent = |share: f64| (share.clamp(0.0, 1.0) * 100.0).round() as u32;
        let report = match ask {
            SupplyReport::Fuel if s.fuel <= 0.0 => Report::FuelEmpty,
            SupplyReport::Fuel => Report::Fuel {
                percent: percent(s.fuel),
                range_nm: s
                    .range
                    .map(|r| (r / opensh_core::units::NAUTICAL_MILE).round() as u32),
            },
            SupplyReport::Oxygen => Report::OxygenReserve(percent(s.oxygen_reserve)),
            SupplyReport::CompressedAir => Report::AirReserve(percent(s.compressed_air)),
        };
        self.report(snapshot.tick, report);
    }
}

/// The multiple of [`DEPTH_CALL_STEP`] the keel passed between two observations (metres),
/// if any (the deepest one passed going down, the shallowest going up; never 0).
#[expect(
    clippy::float_cmp,
    reason = "starting exactly on the mark is not passing it"
)]
fn depth_mark(from: f64, to: f64) -> Option<u32> {
    let step = DEPTH_CALL_STEP;
    let mark = if to > from {
        (to / step).floor() * step
    } else {
        (to / step).ceil() * step
    };
    let passed = mark > 0.0 && (mark - from) * (mark - to) <= 0.0 && mark != from;
    passed.then_some(mark.round() as u32)
}

/// Depth calls on the way down or up come every this many metres.
const DEPTH_CALL_STEP: f64 = 10.0;
