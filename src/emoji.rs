//! Colour emojis (Twemoji pictures, CC-BY 4.0, bundled in the program) for titles and thumbnails.
//! They are drawn from their vector pictures, so they stay sharp at any size.

use image::RgbaImage;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

macro_rules! emojis {
    ($( $c:literal $f:literal ),* $(,)?) => {
        &[ $( ($c, include_bytes!(concat!("../assets/emoji/", $f, ".svg")) as &[u8]) ),* ]
    };
}

/// Every bundled emoji, in the order shown in the pickers.
pub const ALL: &[(char, &[u8])] = emojis![
    '😀' "1f600", '😂' "1f602", '😍' "1f60d", '😎' "1f60e", '🤩' "1f929", '🤔' "1f914", '😮' "1f62e", '😱' "1f631",
    '😭' "1f62d", '😡' "1f621", '🥳' "1f973", '🤯' "1f92f", '😴' "1f634", '🙄' "1f644", '👍' "1f44d", '👎' "1f44e",
    '👏' "1f44f", '🙏' "1f64f", '💪' "1f4aa", '👉' "1f449", '👈' "1f448", '👆' "1f446", '👇' "1f447", '👀' "1f440",
    '✌' "270c", '❤' "2764", '💔' "1f494", '🔥' "1f525", '⭐' "2b50", '✨' "2728", '💯' "1f4af", '✅' "2705",
    '❌' "274c", '❓' "2753", '❗' "2757", '⚠' "26a0", '💡' "1f4a1", '🎉' "1f389", '🎁' "1f381", '🎬' "1f3ac",
    '🎵' "1f3b5", '📷' "1f4f7", '💰' "1f4b0", '🚀' "1f680", '🏆' "1f3c6", '⏰' "23f0", '📌' "1f4cc", '🆕' "1f195",
    '🔴' "1f534", '🌍' "1f30d", '🐜' "1f41c", '🌸' "1f338", '☀' "2600", '⚡' "26a1", '🍕' "1f355", '⚽' "26bd",
    '🎮' "1f3ae",
];

pub fn is_emoji(c: char) -> bool {
    ALL.iter().any(|(e, _)| *e == c)
}

/// The emoji drawn in a `px`×`px` square (kept in memory for the next frames).
pub fn picture(c: char, px: u32) -> Option<Arc<RgbaImage>> {
    let px = px.clamp(1, 2048);
    static CACHE: OnceLock<Mutex<HashMap<(char, u32), Option<Arc<RgbaImage>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(found) = cache.lock().ok()?.get(&(c, px)) {
        return found.clone();
    }
    let made = draw(c, px).map(Arc::new);
    if let Ok(mut map) = cache.lock() {
        if map.len() > 400 {
            map.clear();
        }
        map.insert((c, px), made.clone());
    }
    made
}

fn draw(c: char, px: u32) -> Option<RgbaImage> {
    let data = ALL.iter().find(|(e, _)| *e == c)?.1;
    let tree = resvg::usvg::Tree::from_data(data, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let s = px as f32 / size.width().max(size.height()).max(1.0);
    let mut pm = tiny_skia::Pixmap::new(px, px)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(s, s), &mut pm.as_mut());
    Some(RgbaImage::from_fn(px, px, |x, y| {
        let c = pm.pixel(x, y).map(|p| p.demultiply()).unwrap_or(tiny_skia::ColorU8::from_rgba(0, 0, 0, 0));
        image::Rgba([c.red(), c.green(), c.blue(), c.alpha()])
    }))
}
