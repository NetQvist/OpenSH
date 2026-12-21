//! Tubes and reloads: a boat's launcher from its fit, reload and transfer times, and the
//! per-tick reload progress (part of [`super`]).

use super::*;

impl Launcher {
    pub(super) fn new(fit: &SubmarineFit, reload_factor: f64) -> Self {
        // Whole ticks, as before the reload ran at a rate.
        // The fresh-crew times with `RealisticReload` off; on scales them in `tube_seconds`.
        let seconds = |s: f64| (s * reload_factor * TICKS_PER_SECOND as f64).round() * DT;
        let tubes = fit
            .tubes
            .iter()
            .enumerate()
            .map(|(i, loaded)| Tube {
                stern: i >= fit.fore_tubes as usize,
                loaded: *loaded,
                reloading: None,
                unloading: false,
                reload_order: 0,
                work_total: 0.0,
                door: Door::default(),
                loaded_on: 0,
            })
            .collect();
        let s = fit.slots;
        let fore_room = fit.fore_reserve.len().max(s.fore_intern + s.fore_extra);
        let slots = StoreSlots {
            // Extra places count from the end of the bow room's store.
            fore_intern: fore_room - s.fore_extra.min(fore_room),
            fore_extra: s.fore_extra.min(fore_room),
            aft_intern: s.aft_intern.max(fit.aft_reserve.len()),
            fore_external: s.fore_external.max(fit.fore_external.len()),
            aft_external: s.aft_external.max(fit.aft_external.len()),
        };
        Self {
            tubes,
            kinds: fit.kinds.clone(),
            fore_reserve: stores::places(&fit.fore_reserve, slots.fore_intern + slots.fore_extra),
            aft_reserve: stores::places(&fit.aft_reserve, slots.aft_intern),
            fore_external: stores::places(&fit.fore_external, slots.fore_external),
            aft_external: stores::places(&fit.aft_external, slots.aft_external),
            fore_reload_seconds: seconds(fit.fore_reload_seconds),
            aft_reload_seconds: seconds(fit.aft_reload_seconds),
            transfer_seconds: seconds(fit.transfer_seconds),
            deck_orders: Vec::new(),
            restows: Vec::new(),
            old_transfer: None,
            securing: 0.0,
            deck_held: false,
            next_order: 0,
            slots,
            auto_loading: true,
            in_port: false,
            salvos: fit.salvos.clone(),
            eject_seconds: fit.eject_seconds,
            mouths: Box::default(),
        }
    }

    /// Starts reloading an empty tube from its room's store: the torpedo in the last
    /// filled place, whatever its type (so the bow room's extra places empty first;
    /// observed by an agent playing the original stock game, 2026-12-12).
    pub(super) fn start_reload(&mut self, tube: usize, realistic: bool) {
        let t = &self.tubes[tube];
        if t.loaded.is_some() || t.reloading.is_some() {
            return;
        }
        if let Some(k) = self.take_last(t.stern) {
            self.begin_work(tube, k, false, realistic);
        }
    }

    /// With "Auto Loading" on (at sea) every empty tube takes the last torpedo of its
    /// room's store ([`Launcher::start_reload`]): a torpedo that reaches an empty store
    /// later (down from the deck, or out of another tube) is loaded too.
    pub(super) fn auto_reload(&mut self, realistic: bool) {
        if !self.auto_loading || self.in_port {
            return;
        }
        for i in 0..self.tubes.len() {
            self.start_reload(i, realistic);
        }
    }

    /// Seconds of tube work in a room (the data's reload time, scaled with
    /// `RealisticReload` on, see [`REALISTIC_RELOAD_FACTOR`]).
    pub(super) fn tube_seconds(&self, stern: bool, realistic: bool) -> f64 {
        let seconds = if stern {
            self.aft_reload_seconds
        } else {
            self.fore_reload_seconds
        };
        let seconds = if realistic {
            (seconds * REALISTIC_RELOAD_FACTOR * TICKS_PER_SECOND as f64).round() * DT
        } else {
            seconds
        };
        seconds.max(DT)
    }

    /// Seconds to move one torpedo between a deck container and its room: the data's
    /// `xfer_time` x 60 s, x [`REALISTIC_RELOAD_FACTOR`] with `RealisticReload` on.
    pub(super) fn transfer_time(&self, realistic: bool) -> f64 {
        let f = if realistic {
            REALISTIC_RELOAD_FACTOR
        } else {
            1.0
        };
        ((self.transfer_seconds * f * TICKS_PER_SECOND as f64).round() * DT).max(DT)
    }

    /// Queues work on a tube: loading torpedo `kind` into it, or (`unloading`) taking it
    /// out into the room's reserve; one reload time either way, in the room's queue.
    pub(super) fn begin_work(
        &mut self,
        tube: usize,
        kind: usize,
        unloading: bool,
        realistic: bool,
    ) {
        let seconds = self.tube_seconds(self.tubes[tube].stern, realistic);
        let t = &mut self.tubes[tube];
        t.reloading = Some((kind, seconds));
        t.work_total = seconds;
        t.unloading = unloading;
        t.reload_order = self.next_order;
        self.next_order += 1;
    }

    /// Runs the reloads down by one tick at the rooms' `rates` (bow, stern); returns the
    /// tubes that finished.
    pub(super) fn tick_reloads(&mut self, rates: [f64; 2]) -> Vec<u8> {
        let mut done = Vec::new();
        // One tube at a time per room (the bow and stern rooms work at the same time, observer,
        // 2026-12-12): the oldest reload works, the others wait.
        let oldest = |stern: bool, tubes: &[Tube]| {
            tubes
                .iter()
                .enumerate()
                .filter(|(_, t)| t.stern == stern && t.reloading.is_some())
                .min_by_key(|(_, t)| t.reload_order)
                .map(|(i, _)| i)
        };
        let active = [oldest(false, &self.tubes), oldest(true, &self.tubes)];
        let mut unloaded = Vec::new();
        for (i, t) in self.tubes.iter_mut().enumerate() {
            if active[usize::from(t.stern)] != Some(i) {
                continue;
            }
            // The tube is worked only with its outer door shut (the observer, 2026-12-13):
            // the work waits while the door closes.
            if t.door.travel > 0.0 {
                continue;
            }
            if let Some((k, work)) = t.reloading {
                let left = work - DT * rates[usize::from(t.stern)].max(0.0);
                // Tolerance for the sum of 0.05 s steps.
                if left <= RELOAD_EPSILON {
                    t.reloading = None;
                    if std::mem::take(&mut t.unloading) {
                        unloaded.push((i, k));
                    } else {
                        t.loaded = Some(k);
                        t.loaded_on = 0;
                        done.push(i as u8);
                    }
                } else {
                    t.reloading = Some((k, left));
                }
            }
        }
        // A torpedo taken out of a tube goes to the first free place of its room's store
        // (observed by an agent playing the original stock game, 2026-12-12; the place was
        // kept free when the work started). Should the store have filled meanwhile, the
        // torpedo stays in its tube.
        for (i, k) in unloaded {
            let stern = self.tubes[i].stern;
            if !self.put_in_room(stern, k) {
                self.tubes[i].loaded = Some(k);
            }
        }
        done
    }
}
