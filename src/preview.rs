//! The preview picture is made away from the window, so the window never waits for a video
//! to be read: it asks for a picture, keeps showing the last one, and swaps when the new one is
//! ready. Only the newest request counts (pictures skipped while dragging are never made),
//! recent pictures are kept to go back and forth quickly, and during playback the next
//! pictures are prepared in advance.

use crate::media::MediaStore;
use crate::model::Project;
use crate::render::{self, TextRenderer};
use image::RgbaImage;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Condvar, Mutex};

/// What a picture shows: project version, picture number, file preview (and which file), size.
pub type FrameKey = (u64, i64, bool, Option<u64>, u32, u32);

pub struct Request {
    pub project: Arc<Project>,
    pub key: FrameKey,
    pub t: f64,
    pub playing: bool,
    /// Changes when the video readers must be restarted (FFmpeg installed, window minimised).
    pub generation: u64,
}

pub struct Done {
    pub key: FrameKey,
    pub img: Arc<RgbaImage>,
}

type Slot = Arc<(Mutex<Option<Request>>, Condvar)>;

pub struct Worker {
    slot: Slot,
    rx: Receiver<Done>,
    stop: Arc<AtomicBool>,
}

/// Pictures kept (about 1 MB each at preview size).
const CACHE: usize = 48;
/// Pictures prepared ahead during playback.
const AHEAD: i64 = 6;

impl Worker {
    pub fn start(text: TextRenderer, ctx: Option<eframe::egui::Context>) -> Worker {
        let slot: Slot = Arc::new((Mutex::new(None), Condvar::new()));
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (s, st) = (slot.clone(), stop.clone());
        std::thread::Builder::new()
            .name("apercu".into())
            .spawn(move || {
                let mut store = MediaStore::new(text.clone());
                let mut generation = 0;
                let mut cache: VecDeque<(FrameKey, Arc<RgbaImage>)> = VecDeque::new();
                loop {
                    let req = {
                        let (lock, cv) = &*s;
                        let mut g = lock.lock().unwrap();
                        while g.is_none() && !st.load(Ordering::Relaxed) {
                            g = cv.wait(g).unwrap();
                        }
                        if st.load(Ordering::Relaxed) {
                            return;
                        }
                        g.take().unwrap()
                    };
                    if req.generation != generation {
                        generation = req.generation;
                        store.reset_video_cache();
                        cache.clear();
                    }
                    let p = &req.project;
                    store.fps = p.fps;
                    let (w, h) = (req.key.4, req.key.5);
                    let cached = cache.iter().find(|(k, _)| *k == req.key).map(|(_, i)| i.clone());
                    let img = match cached {
                        Some(i) => i,
                        None => {
                            let i = Arc::new(render::render_frame(p, req.t, w, h, &mut store, &text));
                            store.prune();
                            remember(&mut cache, req.key, i.clone());
                            i
                        }
                    };
                    if tx.send(Done { key: req.key, img }).is_err() {
                        return;
                    }
                    if let Some(c) = &ctx {
                        c.request_repaint();
                    }
                    // Playing: prepare the next pictures while nothing else is asked.
                    if req.playing {
                        let fps = p.fps.max(1.0);
                        let end = p.duration();
                        for k in 1..=AHEAD {
                            if s.0.lock().unwrap().is_some() || st.load(Ordering::Relaxed) {
                                break;
                            }
                            let n = req.key.1 + k;
                            let t = (n as f64 + 0.01) / fps;
                            if t >= end {
                                break;
                            }
                            let key = (req.key.0, n, req.key.2, req.key.3, w, h);
                            if cache.iter().any(|(c, _)| *c == key) {
                                continue;
                            }
                            let i = Arc::new(render::render_frame(p, t, w, h, &mut store, &text));
                            remember(&mut cache, key, i);
                        }
                    }
                }
            })
            .expect("preview thread");
        Worker { slot, rx, stop }
    }

    /// Ask for a picture (replaces any request not started yet).
    pub fn request(&self, r: Request) {
        let (lock, cv) = &*self.slot;
        *lock.lock().unwrap() = Some(r);
        cv.notify_one();
    }

    /// The newest picture made since the last call.
    pub fn latest(&self) -> Option<Done> {
        let mut last = None;
        while let Ok(d) = self.rx.try_recv() {
            last = Some(d);
        }
        last
    }

    /// True while a request is waiting to be started.
    pub fn pending(&self) -> bool {
        self.slot.0.lock().unwrap().is_some()
    }
}

fn remember(cache: &mut VecDeque<(FrameKey, Arc<RgbaImage>)>, key: FrameKey, img: Arc<RgbaImage>) {
    cache.retain(|(k, _)| *k != key);
    cache.push_back((key, img));
    // At most CACHE pictures, and at most about 200 MB (big pictures on a large screen).
    let bytes = |c: &VecDeque<(FrameKey, Arc<RgbaImage>)>| c.iter().map(|(_, i)| i.as_raw().len()).sum::<usize>();
    while cache.len() > CACHE || cache.len() > 1 && bytes(cache) > 200_000_000 {
        cache.pop_front();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.slot.1.notify_all();
    }
}
