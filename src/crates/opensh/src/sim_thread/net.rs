//! The multiplayer lockstep on the simulation thread ([`ReplayMode::Net`],
//! `crate::net_game::lockstep`, ADR 0025): the lockstep's messages, the batch's limits and
//! what a client shows.

use super::*;

impl Runner {
    /// Runs at the compression `asked`; raising past a held ceiling does not take
    /// (`compression_watch`): the compression shown is the one held.
    pub(super) fn apply_compression(&mut self, asked: u32) {
        let asked = asked.clamp(1, 1 << 20);
        self.compression = self.ceiling.map_or(asked, |m| asked.min(m.max(1)));
        if self.compression < asked {
            self.urgent = true;
        }
    }

    /// A message of the multiplayer lockstep ([`SimControl::Net`]).
    pub(super) fn net_control(&mut self, message: crate::net_game::NetControl) {
        use crate::net_game::NetControl as N;
        let Some(net) = self.net.as_mut() else {
            return;
        };
        match message {
            N::Ticks(t) => {
                if net.take_ticks(t).is_some() {
                    self.urgent = true;
                }
            }
            N::Asked {
                player,
                compression,
            } => {
                if let Some(c) = net.ask(player, compression) {
                    self.apply_compression(c);
                }
            }
            N::Gone(p) => {
                if let Some(c) = net.forget(p) {
                    self.apply_compression(c);
                }
            }
            N::Resync(p) => net.answer_resync(&self.state, p, self.compression),
            N::Replace(state) => {
                self.state = *state;
                net.replaced(self.state.tick);
                self.snapshots = Default::default();
                self.mission_revision = None;
                self.reanchor();
                self.urgent = true;
            }
            N::HostGone => net.host_gone(),
            N::Status(reply) => {
                let _ = reply.send(net.status(&self.state));
            }
            N::Results(reply) => {
                let _ = reply.send(crate::net_game::results::of_state(&self.state, net.seats()));
            }
            N::StopAt(t) => net.stop_at(t),
            N::Disturb(u) => {
                if let Some(b) = self.state.bodies.get_mut(u.index()) {
                    b.position.z += 1.0;
                }
            }
        }
    }

    /// The ticks a batch runs under the lockstep (`behind`: those the pacer has due): a
    /// client runs every tick the host allowed at once; the host waits for the slowest
    /// client, no backlog building up meanwhile.
    pub(super) fn net_behind(&mut self, now: Instant, behind: u64) -> u64 {
        let Some(net) = self.net.as_ref() else {
            return behind;
        };
        let Some(limit) = net.tick_limit(self.state.tick.0, self.compression) else {
            return behind;
        };
        let left = limit.saturating_sub(self.state.tick.0);
        if net.is_follow() {
            left
        } else if left < behind {
            self.pacer = Pacer::new(now, self.state.tick.0 + left, self.compression);
            left
        } else {
            behind
        }
    }

    /// A client's batch end: more ticks allowed, else it waits for the host; it publishes
    /// at the host's rate and comes back to acknowledge (`None`: not a client).
    pub(super) fn follow_end(&mut self, clock: &impl Fn() -> Instant) -> Option<Instant> {
        let net = self.net.as_ref().filter(|n| n.is_follow())?;
        self.behind = net.has_work(self.state.tick.0);
        // Shown at the host's rate (the display clock follows it).
        self.effective = f64::from(net.shown_compression().unwrap_or(0));
        if self.urgent || (self.unpublished && self.publish.is_empty()) {
            self.send_snapshot();
        }
        Some(clock() + crate::net_game::lockstep::ACK_EVERY)
    }

    /// What a publish shows: the boat seen from (a battle's machine: its own), the
    /// compression and the pause (a client: the host's).
    pub(super) fn shown(&self) -> (Option<opensh_sim::UnitId>, u32, bool) {
        let viewer = match &self.net {
            Some(n) => n.viewer(),
            None => self.state.player(),
        };
        match self.net.as_ref().and_then(|n| n.shown_compression()) {
            Some(0) => (viewer, self.compression, true),
            Some(c) => (viewer, c, false),
            None => (viewer, self.compression, self.paused),
        }
    }

    /// This machine's player asks for compression `c`: in a battle every player asks and
    /// the host runs the lowest asked; a client's goes to the host.
    pub(super) fn compression_asked(&mut self, c: u32) {
        let asked = match self.net.as_mut() {
            Some(n) => n.ask(opensh_net::PlayerId(0), c),
            None => Some(c),
        };
        if let Some(c) = asked {
            self.apply_compression(c);
        }
    }

    /// After a step under the lockstep (its hash noted or compared); true on a client.
    pub(super) fn net_after_step(&mut self) -> bool {
        let Some(n) = self.net.as_mut() else {
            return false;
        };
        n.after_step(&self.state);
        n.is_follow()
    }
}
