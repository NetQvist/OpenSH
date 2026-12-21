//! Rendering a block: the voices' parameters and the mix of voices and streams.

use super::*;

impl Mixer {
    /// Target `[left, right]` gains of a voice for the coming block, its playback rate and
    /// its low-pass coefficient.
    pub(super) fn voice_params(&self, v: &Voice, gain: f32) -> ([f32; 2], f64, f32) {
        let bus = self.buses[v.bus].value;
        let mut g = gain
            * bus
            * self.category_gain(v.category, gain)
            * spatial::occlusion_gain(v.occlusion);
        if v.exterior {
            g *= self.env.exterior_gain;
        }
        let mut rate = v.base_rate * v.pitch.value as f64;
        let gains = match &v.spatial {
            Some(s) => {
                let d = s.position.distance(self.listener.position);
                g *= spatial::distance_gain(d, s.min_radius, s.max_radius, self.env.rolloff);
                rate *= spatial::doppler(
                    &self.listener,
                    s.position,
                    s.velocity,
                    s.doppler,
                    self.env.speed_of_sound,
                ) as f64;
                let [l, r] =
                    spatial::pan_gains(spatial::pan(&self.listener, s.position, s.min_radius));
                [g * l, g * r]
            }
            None if v.buffer.channels == 1 => {
                let c = std::f32::consts::FRAC_1_SQRT_2;
                [g * c, g * c]
            }
            None => [g, g],
        };
        let cutoff = spatial::cutoff(self.env.exterior_cutoff_hz, v.exterior, v.occlusion);
        let a = spatial::lowpass_coefficient(cutoff, self.sample_rate);
        (gains, rate, a)
    }

    /// The gain the level of channel `category` × the master level gives a voice heard at
    /// `gain` (`bank::level_factor_gain`: the levels multiply before the decibel
    /// conversion).
    pub(super) fn category_gain(&self, category: usize, gain: f32) -> f32 {
        let level = self.categories[category].value * self.master_level.value;
        crate::bank::level_factor_gain(gain, level)
    }

    /// Whether voice `v` is beyond its range now (`spatial::beyond_range`).
    fn beyond_range(&self, v: &Voice) -> bool {
        v.spatial.as_ref().is_some_and(|s| {
            let d = s.position.distance(self.listener.position);
            spatial::beyond_range(d, s.min_radius, s.max_radius)
        })
    }

    pub(super) fn mix_block(&mut self, frames: usize) {
        let acc = &mut self.acc[..frames * 2];
        acc.fill(0.0);
        for b in &mut self.buses {
            b.advance(frames);
        }
        for c in &mut self.categories {
            c.advance(frames);
        }
        self.master_level.advance(frames);
        let mut i = 0;
        while i < self.streams.len() {
            if self.mix_stream(i, frames) {
                let s = self.streams.swap_remove(i);
                s.shared.ended.store(true, Ordering::Release);
                self.retire_event(Event::StreamFinished {
                    id: s.id,
                    ring: s.ring,
                });
            } else {
                i += 1;
            }
        }
        let master_start = self.master.value;
        let master_end = self.master.advance(frames);

        let mut i = 0;
        while i < self.voices.len() {
            let finished = self.mix_voice(i, frames);
            if finished {
                let v = self.voices.swap_remove(i);
                self.retire(v.id, v.buffer);
            } else {
                i += 1;
            }
        }

        let acc = &mut self.acc[..frames * 2];
        let step = (master_end - master_start) / frames.max(1) as f32;
        for (f, pair) in acc.chunks_exact_mut(2).enumerate() {
            let m = master_start + step * (f + 1) as f32;
            pair[0] *= m;
            pair[1] *= m;
        }
    }

    /// Mixes stream `i` into the accumulator; returns true when it has ended. Never decodes:
    /// an empty ring yields silence (counted as an underrun) until the decoder catches up.
    pub(super) fn mix_stream(&mut self, i: usize, frames: usize) -> bool {
        let bus = self.buses[self.streams[i].bus].value;
        let category = self.streams[i].category;
        let s = &mut self.streams[i];
        let gain = s.gain.advance(frames);
        let f0 = s.fade.value;
        let f1 = s.fade.advance(frames);
        let bus = bus * {
            let level = self.categories[category].value * self.master_level.value;
            crate::bank::level_factor_gain(gain, level)
        };
        let target = gain * bus * f1;
        let from = if s.fresh { gain * bus * f0 } else { s.last };
        s.fresh = false;
        let inv = 1.0 / frames.max(1) as f32;
        let mut finished = false;
        let mut starved = false;
        for k in 0..frames {
            while s.frac >= 1.0 {
                // The decoder pushes whole stereo frames, so a left sample implies its
                // right. It sets `ended` after its last push: with `ended` read first, a
                // pop that still finds nothing means the stream is over.
                let mut left = s.ring.pop().ok();
                if left.is_none() && s.shared.ended.load(Ordering::Acquire) {
                    left = s.ring.pop().ok();
                    finished = left.is_none();
                }
                let Some(l) = left else { break };
                let r = s.ring.pop().unwrap_or(0);
                s.cur = s.next;
                s.next = [l as f32 * (1.0 / 32768.0), r as f32 * (1.0 / 32768.0)];
                s.frac -= 1.0;
                s.have = (s.have + 1).min(2);
                s.shared.consumed_frames.fetch_add(1, Ordering::Release);
            }
            if finished {
                break;
            }
            if s.frac >= 1.0 {
                // No data yet (not counted before playback began).
                starved = s.have == 2;
                break;
            }
            let t = (k + 1) as f32 * inv;
            let g = from + (target - from) * t;
            let fr = s.frac as f32;
            self.acc[2 * k] += (s.cur[0] + (s.next[0] - s.cur[0]) * fr) * g;
            self.acc[2 * k + 1] += (s.cur[1] + (s.next[1] - s.cur[1]) * fr) * g;
            s.frac += s.rate;
        }
        if starved {
            s.shared.underruns.fetch_add(1, Ordering::Relaxed);
        }
        s.last = target;
        finished || (s.stopping && s.fade.done() && s.fade.value <= 0.0)
    }

    /// Mixes voice `i` into the accumulator; returns true when it has ended.
    pub(super) fn mix_voice(&mut self, i: usize, frames: usize) -> bool {
        let mut start = 0;
        {
            let v = &mut self.voices[i];
            if v.delay as usize >= frames {
                v.delay -= frames as u32;
                // Stopped before it was heard: end at once.
                return v.stopping;
            }
            start = start.max(v.delay as usize);
            v.delay = 0;
        }
        let n = frames - start;
        if self.beyond_range(&self.voices[i]) {
            // Beyond its range a source is stopped outright: a one-shot ends (one that
            // starts out there is never heard), a loop is silent, its place held, and is
            // heard again from silence once back in range.
            let v = &mut self.voices[i];
            if !v.looping {
                return true;
            }
            v.gain.advance(n);
            v.pitch.advance(n);
            v.fade.advance(n);
            v.last = [0.0; 2];
            v.fresh = false;
            v.heard = 0.0;
            return v.stopping && v.fade.done() && v.fade.value <= 0.0;
        }
        let (gain, fade_start, fade_end) = {
            let v = &mut self.voices[i];
            let g = v.gain.advance(n);
            // The pitch ramps per block like the gain (`Command::SetPitch`).
            v.pitch.advance(n);
            let f0 = v.fade.value;
            let f1 = v.fade.advance(n);
            (g, f0, f1)
        };
        let (target, rate, a) = {
            let v = &self.voices[i];
            self.voice_params(v, gain)
        };
        let v = &mut self.voices[i];
        // Gains ramp from last block's to this block's target, times the fade envelope.
        let from = if v.fresh { target } else { v.last };
        v.fresh = false;
        let buf = &*v.buffer;
        let frames_src = buf.frames();
        let stereo = buf.channels == 2;
        let mono_mix = v.spatial.is_some();
        let inv_n = 1.0 / n.max(1) as f32;
        let mut ended = false;
        for k in 0..n {
            let t = (k + 1) as f32 * inv_n;
            let fade = fade_start + (fade_end - fade_start) * t;
            let gl = (from[0] + (target[0] - from[0]) * t) * fade;
            let gr = (from[1] + (target[1] - from[1]) * t) * fade;

            let p = v.pos;
            let i0 = p as usize;
            let frac = (p - i0 as f64) as f32;
            let i1 = if i0 + 1 < frames_src {
                i0 + 1
            } else if v.looping {
                0
            } else {
                i0
            };
            let (mut l, mut r) = if stereo {
                let l = buf.get(i0, 0) + (buf.get(i1, 0) - buf.get(i0, 0)) * frac;
                let r = buf.get(i0, 1) + (buf.get(i1, 1) - buf.get(i0, 1)) * frac;
                if mono_mix {
                    let m = 0.5 * (l + r);
                    (m, m)
                } else {
                    (l, r)
                }
            } else {
                let s = buf.get(i0, 0) + (buf.get(i1, 0) - buf.get(i0, 0)) * frac;
                (s, s)
            };
            if a < 1.0 {
                v.lp[0] += a * (l - v.lp[0]);
                v.lp[1] += a * (r - v.lp[1]);
                l = v.lp[0];
                r = v.lp[1];
            }
            let o = 2 * (start + k);
            self.acc[o] += l * gl;
            self.acc[o + 1] += r * gr;

            v.pos += rate;
            if v.pos >= frames_src as f64 {
                if v.looping {
                    v.pos %= frames_src as f64;
                } else {
                    ended = true;
                    break;
                }
            }
        }
        v.last = target;
        v.heard = target[0].max(target[1]) * fade_end;
        ended || (v.stopping && v.fade.done() && v.fade.value <= 0.0)
    }
}
