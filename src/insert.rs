//! Putting a file in the middle of the film, and filling the black holes left by deletions.
//!
//! On the main (magnetic) track, a file can be inserted at any moment: the clip under that
//! moment is cut in two and the rest of the film moves right. With « Toutes les pistes », the
//! other tracks move too (their clips cut at the same moment), so the sound stays with its picture.
//! The black clips left by deletions ("trous") are soft: a picture dropped on one takes its
//! exact place, and lengthening a neighbouring clip eats into it instead of pushing the film.

use crate::model::*;

impl Project {
    /// A black hole left by a deletion (the « Noir » colour on the main track).
    pub fn is_filler(&self, c: &Clip) -> bool {
        c.track == MAIN_TRACK && self.media(c.media).is_some_and(|m| m.kind == MediaKind::Color && m.name == "Noir" && m.path.is_none())
    }

    /// Make room of `d` seconds at time `t` on the tracks other than the main one (unlocked
    /// ones): clips after `t` move right, a clip across `t` is cut there; markers follow.
    pub fn ripple_insert(&mut self, t: f64, d: f64) {
        let eps = self.frame() * 0.5;
        let across: Vec<u64> = self
            .clips
            .iter()
            .filter(|c| c.track != MAIN_TRACK && !self.tracks.get(c.track).is_some_and(|tr| tr.locked) && c.start < t - eps && c.end() > t + eps)
            .map(|c| c.id)
            .collect();
        for id in across {
            self.split(id, t);
        }
        for c in self.clips.iter_mut() {
            if c.track != MAIN_TRACK && !self.tracks.get(c.track).is_some_and(|tr| tr.locked) && c.start >= t - eps {
                c.start += d;
            }
        }
        for m in &mut self.markers {
            if m.time >= t - eps {
                m.time += d;
            }
        }
    }

    /// Insert `clip` on the main track at time `t` (cutting the clip there in two). With
    /// `all_tracks`, the other tracks make room too. Returns the new clip's id.
    pub fn insert_at(&mut self, mut clip: Clip, t: f64, all_tracks: bool) -> u64 {
        let eps = self.frame() * 0.5;
        let t = t.clamp(0.0, self.track_end(MAIN_TRACK));
        let under = self.clips.iter().find(|c| c.track == MAIN_TRACK && c.start + eps < t && c.end() - eps > t).map(|c| c.id);
        if let Some(id) = under {
            self.split(id, t);
        }
        // Where the clip goes: the boundary nearest to `t` (after the split, `t` itself).
        let end = self.track_end(MAIN_TRACK);
        let at = self
            .clips
            .iter()
            .filter(|c| c.track == MAIN_TRACK)
            .map(|c| c.start)
            .chain([end])
            .min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()))
            .unwrap_or(0.0);
        if all_tracks {
            self.ripple_insert(at, clip.duration());
        }
        clip.track = MAIN_TRACK;
        clip.start = at - 0.0005;
        clip.transition_len = 0.0;
        let id = clip.id;
        self.clips.push(clip);
        self.pack();
        id
    }

    /// Fill the black hole `gap` with a file: a picture takes its exact length; a video plays
    /// from its start, for the hole's length at most (black stays after it if it is shorter).
    pub fn fill_gap(&mut self, gap: u64, media: u64) -> Option<u64> {
        let g = self.clip(gap).cloned().filter(|c| self.is_filler(c))?;
        let m = self.media(media).cloned().filter(|m| m.kind.is_visual() && m.kind != MediaKind::Title)?;
        let mut c = self.make_clip(media, MAIN_TRACK, g.start)?;
        let len = if m.kind.infinite() { g.duration() } else { c.duration().min(g.duration()) };
        c.src_out = c.src_in + len;
        c.transition_len = 0.0;
        let id = c.id;
        let rest = g.duration() - len;
        self.clips.retain(|x| x.id != gap);
        if rest > self.frame() * 0.5 {
            let mut left = g.clone();
            left.src_in = 0.0;
            left.src_out = rest;
            left.start = g.start + len + 0.0005;
            self.clips.push(left);
        }
        self.clips.push(c);
        self.pack();
        Some(id)
    }

    /// During a trim: give the hole `orig` the length `len` (it disappears below half a frame
    /// and comes back if the trim goes back).
    pub fn set_filler_len(&mut self, orig: &Clip, len: f64) {
        let present = self.clip(orig.id).is_some();
        if len < self.frame() * 0.5 {
            if present {
                self.clips.retain(|x| x.id != orig.id);
            }
            return;
        }
        if !present {
            self.clips.push(orig.clone());
        }
        if let Some(c) = self.clip_mut(orig.id) {
            c.src_in = 0.0;
            c.src_out = len;
        }
    }

    /// The black hole just before or just after a main-track clip, if any.
    pub fn filler_next_to(&self, id: u64, after: bool) -> Option<Clip> {
        let order = self.main_order();
        let k = order.iter().position(|&x| x == id)?;
        let other = if after { order.get(k + 1) } else { k.checked_sub(1).and_then(|j| order.get(j)) }?;
        self.clip(*other).filter(|c| self.is_filler(c)).cloned()
    }
}
