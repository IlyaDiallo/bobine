//! "Couper les blancs": find the quiet passages of a clip's sound and cut them out.

use crate::media::WAVE_RATE;
use crate::model::*;

/// Settings of the silence search.
#[derive(Clone, Copy, PartialEq)]
pub struct SilenceSettings {
    /// Sounds quieter than this (in dB, 0 = loudest) count as silence.
    pub threshold_db: f32,
    /// Only quiet passages at least this long (seconds) are cut.
    pub min_len: f64,
    /// Sound kept on each side of a cut (seconds), so words are not clipped.
    pub margin: f64,
}

impl Default for SilenceSettings {
    fn default() -> Self {
        SilenceSettings { threshold_db: -35.0, min_len: 0.7, margin: 0.15 }
    }
}

/// The quiet passages of a sound (peaks at `WAVE_RATE` per second, 0..255), in seconds of the
/// file, between `from` and `to`, already shrunk by the margin.
pub fn quiet_parts(peaks: &[u8], from: f64, to: f64, s: SilenceSettings) -> Vec<(f64, f64)> {
    let limit = 10f32.powf(s.threshold_db / 20.0) * 255.0;
    let i0 = (from * WAVE_RATE).floor().max(0.0) as usize;
    let i1 = ((to * WAVE_RATE).ceil() as usize).min(peaks.len());
    let mut out = Vec::new();
    let mut run: Option<usize> = None;
    let mut close = |a: usize, b: usize, out: &mut Vec<(f64, f64)>| {
        let (ta, tb) = ((a as f64 / WAVE_RATE).max(from), (b as f64 / WAVE_RATE).min(to));
        if tb - ta >= s.min_len {
            // No margin at the very start or end of the clip: nothing to protect there.
            let a2 = if ta <= from + 1e-6 { ta } else { ta + s.margin };
            let b2 = if tb >= to - 1e-6 { tb } else { tb - s.margin };
            if b2 - a2 > 0.05 {
                out.push((a2, b2));
            }
        }
    };
    for i in i0..i1 {
        let quiet = (peaks[i] as f32) < limit;
        match (quiet, run) {
            (true, None) => run = Some(i),
            (false, Some(a)) => {
                close(a, i, &mut out);
                run = None;
            }
            _ => {}
        }
    }
    if let Some(a) = run {
        close(a, i1.max(a), &mut out);
    }
    // Past the end of the sound (a file whose sound stops early): silence too.
    if to > i1 as f64 / WAVE_RATE + s.min_len && i1 >= i0 {
        let a = (i1 as f64 / WAVE_RATE).max(from);
        match out.last_mut() {
            Some(last) if (last.1 - a).abs() < 0.02 => last.1 = to,
            _ => out.push((a, to)),
        }
    }
    out
}

impl Project {
    /// Cut the given passages (seconds of the file) out of a clip: the clip becomes several
    /// clips, side by side (the gaps close on the magnetic track). Clips of the same file on
    /// other tracks lined up with it (its separated sound) are cut the same way.
    /// Returns how many seconds were removed.
    pub fn cut_out_parts(&mut self, clip_id: u64, parts: &[(f64, f64)]) -> f64 {
        let Some(c) = self.clip(clip_id).cloned() else { return 0.0 };
        let path = self.media(c.media).and_then(|m| m.path.clone());
        let eps = self.frame() * 0.5;
        let twins: Vec<u64> = self
            .clips
            .iter()
            .filter(|o| o.id != c.id && o.track != c.track && (o.start - c.start).abs() < eps && (o.src_in - c.src_in).abs() < 0.01 && (o.speed - c.speed).abs() < 1e-6)
            .filter(|o| path.is_some() && self.media(o.media).and_then(|m| m.path.clone()) == path)
            .map(|o| o.id)
            .collect();
        let mut removed = 0.0;
        for id in std::iter::once(clip_id).chain(twins) {
            removed = self.cut_one(id, parts).max(removed);
        }
        self.pack();
        removed
    }

    fn cut_one(&mut self, clip_id: u64, parts: &[(f64, f64)]) -> f64 {
        let Some(c) = self.clip(clip_id).cloned() else { return 0.0 };
        // What is kept, in seconds of the file.
        let mut keep = Vec::new();
        let mut at = c.src_in;
        let mut sorted: Vec<(f64, f64)> = parts.iter().map(|&(a, b)| (a.max(c.src_in), b.min(c.src_out))).filter(|(a, b)| b > a).collect();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (a, b) in sorted {
            if a > at + 0.02 {
                keep.push((at, a));
            }
            at = at.max(b);
        }
        if c.src_out > at + 0.02 {
            keep.push((at, c.src_out));
        }
        let before = c.duration();
        if keep.len() == 1 && (keep[0].0 - c.src_in).abs() < 1e-9 && (keep[0].1 - c.src_out).abs() < 1e-9 {
            return 0.0;
        }
        let magnetic = self.is_magnetic(c.track);
        self.clips.retain(|x| x.id != clip_id);
        let mut start = c.start;
        let n = keep.len();
        for (i, (a, b)) in keep.into_iter().enumerate() {
            let mut piece = c.clone();
            if i > 0 {
                piece.id = self.new_id();
                piece.transition_len = 0.0;
                piece.fade_in = 0.0;
            }
            if i + 1 < n {
                piece.fade_out = 0.0;
            }
            piece.src_in = a;
            piece.src_out = b;
            // On the magnetic track the order is what counts; elsewhere, side by side.
            piece.start = if magnetic { c.start + (a - c.src_in) / c.speed } else { start };
            start += piece.duration();
            piece.fade_in = piece.fade_in.min(piece.duration() * 0.5);
            piece.fade_out = piece.fade_out.min(piece.duration() * 0.5);
            self.clips.push(piece);
        }
        let after: f64 = start - c.start;
        before - after
    }

    /// Remove the stretch of film time `a`..`b` from every track that is not locked: clips are
    /// shortened or split, and everything after moves back by `b - a`, so all tracks stay in
    /// step. Markers after it move too.
    pub fn ripple_cut_range(&mut self, a: f64, b: f64) {
        let d = b - a;
        if d <= 1e-6 {
            return;
        }
        let eps = 1e-6;
        let locked: Vec<bool> = self.tracks.iter().map(|t| t.locked).collect();
        let shift_keys = |c: &mut Clip, by: f64| {
            for f in &mut c.filters {
                for k in &mut f.keyframes {
                    k.0 = (k.0 - by).max(0.0);
                }
            }
        };
        let old = std::mem::take(&mut self.clips);
        let mut out = Vec::with_capacity(old.len() + 4);
        for mut c in old {
            if locked.get(c.track).copied().unwrap_or(false) {
                out.push(c);
                continue;
            }
            let (s, e) = (c.start, c.end());
            if e <= a + eps {
                out.push(c);
            } else if s >= b - eps {
                c.start = s - d;
                out.push(c);
            } else if s >= a - eps && e <= b + eps {
                // Entirely in the stretch removed.
            } else if s < a && e > b {
                let mut right = c.clone();
                right.id = self.new_id();
                right.src_in = c.src_in + (b - s) * c.speed;
                right.start = a;
                right.transition_len = 0.0;
                right.fade_in = 0.0;
                shift_keys(&mut right, b - s);
                c.src_out = c.src_in + (a - s) * c.speed;
                c.fade_out = 0.0;
                out.push(c);
                out.push(right);
            } else if s < a {
                c.src_out = c.src_in + (a - s) * c.speed;
                c.fade_out = c.fade_out.min(c.duration() * 0.5);
                out.push(c);
            } else {
                c.src_in += (b - s) * c.speed;
                c.start = a;
                c.transition_len = 0.0;
                c.fade_in = c.fade_in.min(c.duration() * 0.5);
                shift_keys(&mut c, b - s);
                out.push(c);
            }
        }
        self.clips = out;
        for m in &mut self.markers {
            if m.time >= b {
                m.time -= d;
            } else if m.time > a {
                m.time = a;
            }
        }
        self.pack();
    }

    /// Cut a clip's quiet passages (seconds of its file) out of the whole film, on every track.
    pub fn cut_parts_everywhere(&mut self, clip_id: u64, parts: &[(f64, f64)]) -> f64 {
        let Some(c) = self.clip(clip_id).cloned() else { return 0.0 };
        let mut spans: Vec<(f64, f64)> = parts
            .iter()
            .map(|&(x, y)| (x.max(c.src_in), y.min(c.src_out)))
            .filter(|(x, y)| y > x)
            .map(|(x, y)| (c.start + (x - c.src_in) / c.speed, c.start + (y - c.src_in) / c.speed))
            .collect();
        spans.sort_by(|p, q| p.0.total_cmp(&q.0));
        let mut removed = 0.0;
        // From the last to the first, so the earlier times stay valid.
        for (a, b) in spans.into_iter().rev() {
            self.ripple_cut_range(a, b);
            removed += b - a;
        }
        removed
    }
}
