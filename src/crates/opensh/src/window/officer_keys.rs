//! The weapons officer's commands of the key table with no key in any set: the solution
//! he computes (`WP_Compute_solution`) and the gun commands (`Activate_*gun`,
//! `Deactivate_gun`, `Gun_manual_mode`). The officers' status reports are
//! `EventLog::status_report`.

use super::*;
use crate::keymap::GunKey;
use opensh_gamesound::speech::{Report, SolutionLine};
use opensh_hud::guns_ui::GunAction as G;
use opensh_sim::guns::{FireMode, GunStation};

impl Game {
    /// The weapons officer's solution (`WP_Compute_solution`): "Computing solution for
    /// forward / aft tubes!" by the selected tube, then, with a target (the TDC's lock,
    /// else the contact in the view) whose card he can fill, the lock and his data to the
    /// TDC as his "Solution to target" gives them and "Solution ready, sir!"; else "Cannot
    /// compute solution for … tubes!". Refused at the realism setting without his help.
    /// The lines come at once (*ours*: the original's timing is not observed).
    pub(super) fn compute_solution(&mut self) {
        let Some(snap) = self.link.latest() else {
            return;
        };
        let Some(p) = snap.player.as_ref() else {
            return;
        };
        if p.realism.no_weapon_officer_assist {
            let line = self.log.messages().text(crate::text_ids::NO_OFFICER_ASSIST);
            self.log.push(snap.tick, line.into());
            self.hud.dirty = true;
            return;
        }
        let aft = p
            .tubes
            .iter()
            .find(|t| t.index == self.fire.tube)
            .is_some_and(|t| t.stern);
        let locked = p.tdc.as_ref().and_then(|t| t.tdc.lock).is_some();
        let ctx = AttackContext {
            snap: &snap,
            view_bearing: self.view_bearing(&snap),
            pick: TargetPick::of_view(&self.view),
        };
        let card = self.attack.card(&ctx);
        let ready = p.tdc.is_some()
            && card.target.is_some()
            && card.range.is_some()
            && card.aob.is_some()
            && card.speed.is_some();
        let tick = snap.tick;
        self.log
            .report_asked(tick, Report::Solution(SolutionLine::Computing { aft }));
        if ready {
            if !locked {
                self.attack_action(AttackAction::Lock);
            }
            self.attack_action(AttackAction::Send);
            self.log
                .report_asked(tick, Report::Solution(SolutionLine::Ready));
        } else {
            self.log
                .report_asked(tick, Report::Solution(SolutionLine::Cannot { aft }));
        }
        self.hud.dirty = true;
    }

    /// A gun command of the key table ([`GunKey`]). `Activate_*`: the gun manned and its
    /// station taken (the flak commands their seat), as the deck stations' keys allow
    /// (not dived); `Deactivate_gun`: the crew of the gun shown below, at no gun every
    /// manned gun's, none manned: the gun's "not active" report; `Gun_manual_mode`: the gun
    /// shown between the player's hand (he lays and fires it, `crate::gun_hand`; taken on
    /// entering a gun station) and its crew's (fire at will) (*ours*: the data names the
    /// modes, "%s not auto / not manual, sir!", strings 656, 657).
    pub(super) fn gun_command(&mut self, key: GunKey) {
        let stations = self.scene.combat_view.stations.clone();
        let shown = match self.station() {
            Station::DeckGun => Some(GunStation::Deck),
            Station::FlakGun => Some(GunStation::Flak),
            _ => None,
        };
        let tick = self.link.latest().map(|s| s.tick);
        match key {
            GunKey::Activate(seat) => {
                let station = if seat.is_some() {
                    Station::FlakGun
                } else {
                    Station::DeckGun
                };
                if !self.station_available(station) {
                    tracing::info!("{station:?}: not while submerged");
                    return;
                }
                let gun = keys::gun_station(seat.is_some());
                let man = G::Man(gun, Some(true));
                if !stations.iter().any(|v| v.station == gun) {
                    if let Some(t) = tick {
                        let line = keys::gun_refusal(man, &stations, self.log.messages());
                        self.log.push(t, line);
                    }
                    return;
                }
                self.order(Action::Gun(man));
                match seat.and_then(|s| self.view.stations.flak_index(s)) {
                    Some(i) => {
                        self.set_station(Station::FlakGun);
                        self.view.enter_gun(ViewMode::Flak, Some(i));
                    }
                    None => self.set_station(station),
                }
            }
            GunKey::Deactivate => {
                let manned: Vec<GunStation> = stations
                    .iter()
                    .filter(|v| v.manned && shown.is_none_or(|s| s == v.station))
                    .map(|v| v.station)
                    .collect();
                if manned.is_empty() {
                    let refusal = match shown {
                        Some(GunStation::Deck) => opensh_sim::crew::CrewRefusal::DeckGunNotCrewed,
                        _ => opensh_sim::crew::CrewRefusal::FlakNotActive,
                    };
                    if let Some(t) = tick {
                        self.log.report_asked(t, Report::Refusal(refusal));
                    }
                }
                for s in manned {
                    self.order(Action::Gun(G::Man(s, Some(false))));
                }
            }
            GunKey::ManualMode => {
                let Some(s) = shown else {
                    tracing::info!("Gun_manual_mode: no gun shown");
                    return;
                };
                // To the crew: they fire at will; to the player: the crew holds while he
                // lays (the frame hands the gun over, `Game::gun_hand_frame`).
                self.gun_hand.manual = !self.gun_hand.manual;
                let mode = if self.gun_hand.manual {
                    FireMode::Hold
                } else {
                    FireMode::FireAtWill
                };
                self.order(Action::Gun(G::Mode(s, mode)));
            }
        }
        self.hud.dirty = true;
    }
}
