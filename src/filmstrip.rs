//! Pictures of the timeline's video clips: each tile shows the film at its own moment.
//!
//! Frames are read in the background (two at a time, newest requests first) on a grid of times
//! that doubles or halves with the zoom, so zooming reuses most pictures. While a frame is not
//! ready, the nearest one already read stands in.

use eframe::egui::{self, TextureHandle, TextureOptions};
use image::RgbaImage;
use std::collections::{BTreeMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};

pub const W: u32 = 160;
pub const H: u32 = 90;
/// Pictures kept (160×90: about 35 MB).
const KEEP: usize = 600;
/// Requests waiting at most: older ones are dropped (the view has moved on).
const WAITING: usize = 64;
const WORKERS: usize = 2;

type Key = (u64, i64);

struct Queue {
    items: Vec<(Key, String)>,
    stop: bool,
}

pub struct Filmstrip {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    done: Receiver<(Key, Option<RgbaImage>)>,
    done_tx: Sender<(Key, Option<RgbaImage>)>,
    pending: HashSet<Key>,
    /// Frames that could not be read (not asked again).
    failed: HashSet<Key>,
    pics: BTreeMap<Key, (TextureHandle, u64)>,
    tick: u64,
    started: bool,
    ctx: Option<egui::Context>,
}

impl Drop for Filmstrip {
    fn drop(&mut self) {
        let (lock, cv) = &*self.queue;
        lock.lock().unwrap().stop = true;
        cv.notify_all();
    }
}

impl Default for Filmstrip {
    fn default() -> Self {
        let (done_tx, done) = channel();
        Filmstrip {
            queue: Arc::new((Mutex::new(Queue { items: Vec::new(), stop: false }), Condvar::new())),
            done,
            done_tx,
            pending: HashSet::new(),
            failed: HashSet::new(),
            pics: BTreeMap::new(),
            tick: 0,
            started: false,
            ctx: None,
        }
    }
}

/// Source time (seconds) to the grid key: milliseconds.
fn ms(t: f64) -> i64 {
    (t * 1000.0).round() as i64
}

/// The grid step (seconds of film) for tiles showing `per_tile` seconds each: a power of two,
/// at least one picture at 25 per second.
pub fn grid(per_tile: f64) -> f64 {
    let g = 2f64.powf(per_tile.max(0.04).log2().round());
    g.max(0.04)
}

/// The grid time nearest to `t`.
pub fn snap(t: f64, grid: f64) -> f64 {
    ((t / grid).round() * grid).max(0.0)
}

impl Filmstrip {
    fn start(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        for _ in 0..WORKERS {
            let q = self.queue.clone();
            let tx = self.done_tx.clone();
            let ctx = self.ctx.clone();
            std::thread::Builder::new()
                .name("filmstrip".into())
                .spawn(move || loop {
                    let job = {
                        let (lock, cv) = &*q;
                        let mut g = lock.lock().unwrap();
                        while g.items.is_empty() && !g.stop {
                            g = cv.wait(g).unwrap();
                        }
                        if g.stop {
                            return;
                        }
                        g.items.pop()
                    };
                    let Some((key, path)) = job else { continue };
                    let img = crate::media::frame_image(&path, key.1 as f64 / 1000.0, W, H);
                    if tx.send((key, img)).is_err() {
                        return;
                    }
                    if let Some(c) = &ctx {
                        c.request_repaint();
                    }
                })
                .expect("filmstrip thread");
        }
    }

    /// Take in the pictures read since last time.
    pub fn poll(&mut self, ctx: &egui::Context) {
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
        self.tick += 1;
        while let Ok((key, img)) = self.done.try_recv() {
            self.pending.remove(&key);
            match img {
                Some(img) => {
                    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                    let tex = ctx.load_texture(format!("strip{}_{}", key.0, key.1), ci, TextureOptions::LINEAR);
                    self.pics.insert(key, (tex, self.tick));
                }
                None => {
                    self.failed.insert(key);
                }
            }
        }
        if self.pics.len() > KEEP {
            let mut ages: Vec<(u64, Key)> = self.pics.iter().map(|(k, (_, t))| (*t, *k)).collect();
            ages.sort();
            for (_, k) in ages.into_iter().take(self.pics.len() - KEEP * 9 / 10) {
                self.pics.remove(&k);
            }
        }
    }

    /// The picture of `media` at film time `t` (seconds, on the grid), asking for it when missing;
    /// meanwhile the nearest picture of that file already read.
    pub fn picture(&mut self, media: u64, path: &str, t: f64) -> Option<TextureHandle> {
        let key = (media, ms(t));
        if let Some((tex, used)) = self.pics.get_mut(&key) {
            *used = self.tick;
            return Some(tex.clone());
        }
        if !self.pending.contains(&key) && !self.failed.contains(&key) {
            self.start();
            self.pending.insert(key);
            let (lock, cv) = &*self.queue;
            let mut g = lock.lock().unwrap();
            g.items.push((key, path.to_string()));
            if g.items.len() > WAITING {
                let n = g.items.len() - WAITING;
                for (k, _) in g.items.drain(..n) {
                    self.pending.remove(&k);
                }
            }
            cv.notify_one();
        }
        self.nearest(key)
    }

    fn nearest(&self, key: Key) -> Option<TextureHandle> {
        let before = self.pics.range((key.0, i64::MIN)..=key).next_back();
        let after = self.pics.range(key..=(key.0, i64::MAX)).next();
        match (before, after) {
            (Some(b), Some(a)) => Some(if key.1 - b.0 .1 <= a.0 .1 - key.1 { b.1 .0.clone() } else { a.1 .0.clone() }),
            (Some(b), None) => Some(b.1 .0.clone()),
            (None, Some(a)) => Some(a.1 .0.clone()),
            (None, None) => None,
        }
    }

    /// Pictures read for this file.
    pub fn count(&self, media: u64) -> usize {
        self.pics.range((media, i64::MIN)..=(media, i64::MAX)).count()
    }
}
