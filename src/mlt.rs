//! Import of MLT XML projects (the open project format written by Shotcut and other MLT editors).
//! Brings in: picture size and frame rate, files, tracks, clip positions and trims, gaps,
//! transitions between clips, speed changes, and text overlays. Other filters are not converted.

use crate::media;
use crate::model::*;
use roxmltree::{Document, Node};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct ImportReport {
    pub project: Project,
    pub notes: Vec<String>,
}

fn props(n: Node) -> HashMap<String, String> {
    n.children()
        .filter(|c| c.has_tag_name("property"))
        .filter_map(|c| Some((c.attribute("name")?.to_string(), c.text().unwrap_or("").to_string())))
        .collect()
}

/// MLT time: frames ("125"), clock ("00:00:05.000") or SMPTE ("00:00:05:00").
pub fn parse_time(s: &str, fps: f64) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if s.contains(':') {
        let parts: Vec<&str> = s.split(':').collect();
        let num = |x: &str| x.replace(',', ".").parse::<f64>().ok();
        return match parts.len() {
            4 => Some(num(parts[0])? * 3600.0 + num(parts[1])? * 60.0 + num(parts[2])? + num(parts[3])? / fps),
            3 => {
                if let Some((sec, fr)) = parts[2].split_once(';') {
                    Some(num(parts[0])? * 3600.0 + num(parts[1])? * 60.0 + num(sec)? + num(fr)? / fps)
                } else {
                    Some(num(parts[0])? * 3600.0 + num(parts[1])? * 60.0 + num(parts[2])?)
                }
            }
            2 => Some(num(parts[0])? * 60.0 + num(parts[1])?),
            _ => None,
        };
    }
    s.parse::<f64>().ok().map(|f| f / fps)
}

pub fn parse_color(s: &str) -> [u8; 4] {
    let t = s.trim().to_lowercase();
    match t.as_str() {
        "black" => return [0, 0, 0, 255],
        "white" => return [255, 255, 255, 255],
        "transparent" => return [0, 0, 0, 0],
        "red" => return [255, 0, 0, 255],
        "green" => return [0, 128, 0, 255],
        "blue" => return [0, 0, 255, 255],
        _ => {}
    }
    let hex = |h: &str| u8::from_str_radix(h, 16).unwrap_or(0);
    if let Some(h) = t.strip_prefix("0x") {
        if h.len() == 8 {
            return [hex(&h[0..2]), hex(&h[2..4]), hex(&h[4..6]), hex(&h[6..8])];
        }
    }
    let h = t.trim_start_matches('#');
    match h.len() {
        6 => [hex(&h[0..2]), hex(&h[2..4]), hex(&h[4..6]), 255],
        // Qt style #AARRGGBB
        8 => [hex(&h[2..4]), hex(&h[4..6]), hex(&h[6..8]), hex(&h[0..2])],
        _ => [0, 0, 0, 255],
    }
}

/// Text carried by a text filter on a producer or entry, if any.
fn text_of(n: Node, height: u32) -> Option<TextStyle> {
    for f in n.children().filter(|c| c.has_tag_name("filter")) {
        let p = props(f);
        let svc = p.get("mlt_service").map(|s| s.as_str()).unwrap_or("");
        if !matches!(svc, "dynamictext" | "qtext" | "richtext" | "text") {
            continue;
        }
        let raw = p.get("argument").or_else(|| p.get("text")).or_else(|| p.get("html")).cloned().unwrap_or_default();
        let text = strip_tags(&raw).trim().to_string();
        if text.is_empty() {
            continue;
        }
        let mut st = TextStyle { text, ..Default::default() };
        if let Some(sz) = p.get("size").and_then(|s| s.parse::<f32>().ok()) {
            st.size = (sz / height.max(1) as f32).clamp(0.02, 0.4);
        }
        if let Some(c) = p.get("fgcolour").or_else(|| p.get("fgcolor")) {
            st.color = parse_color(c);
        }
        if let Some(c) = p.get("bgcolour") {
            let bg = parse_color(c);
            if bg[3] > 0 {
                st.background = true;
                st.bg_color = bg;
            }
        }
        st.pos = match p.get("valign").map(|s| s.as_str()) {
            Some("top") => TextPos::Top,
            Some("bottom") => TextPos::Bottom,
            _ => TextPos::Center,
        };
        return Some(st);
    }
    None
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for ch in s.chars() {
        match ch {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ").replace("&amp;", "&")
}

struct Ctx<'a> {
    base: PathBuf,
    fps: f64,
    height: u32,
    by_id: HashMap<&'a str, Node<'a, 'a>>,
    media_by_key: HashMap<String, u64>,
    missing: Vec<String>,
}

/// What one producer becomes: a media, possibly a title style, and a speed.
struct Source {
    media: u64,
    text: Option<TextStyle>,
    speed: f64,
}

fn source_for(p: &mut Project, cx: &mut Ctx, node: Node) -> Option<Source> {
    let pr = props(node);
    let svc = pr.get("mlt_service").cloned().unwrap_or_default();
    let text = text_of(node, cx.height);
    let len = pr.get("length").and_then(|l| parse_time(l, cx.fps));
    let mut speed = 1.0;
    if svc == "color" || svc == "colour" {
        let color = parse_color(pr.get("resource").map(|s| s.as_str()).unwrap_or("black"));
        if text.is_some() || color[3] == 0 {
            let id = p.add_media(Media { id: 0, name: "Titre".into(), path: None, kind: MediaKind::Title, duration: 3600.0, duration_known: true, width: 0, height: 0, has_audio: false, color: [0; 4] });
            let mut st = text.unwrap_or(TextStyle { text: " ".into(), ..Default::default() });
            if color[3] > 0 {
                st.background = true;
                st.bg_color = color;
            }
            return Some(Source { media: id, text: Some(st), speed });
        }
        let key = format!("color:{color:?}");
        if let Some(&id) = cx.media_by_key.get(&key) {
            return Some(Source { media: id, text: None, speed });
        }
        let id = p.add_media(Media {
            id: 0,
            name: pr.get("shotcut:caption").cloned().unwrap_or_else(|| "Couleur".into()),
            path: None,
            kind: MediaKind::Color,
            duration: 3600.0,
            duration_known: true,
            width: 0,
            height: 0,
            has_audio: false,
            color,
        });
        cx.media_by_key.insert(key, id);
        return Some(Source { media: id, text: None, speed });
    }
    let mut resource = pr.get("warp_resource").or_else(|| pr.get("resource")).cloned()?;
    if svc.starts_with("timewarp") {
        speed = pr.get("warp_speed").and_then(|s| s.parse::<f64>().ok()).unwrap_or(1.0).abs().max(0.01);
        if let Some((sp, rest)) = resource.split_once(':') {
            if sp.parse::<f64>().is_ok() {
                resource = rest.to_string();
            }
        }
    }
    if resource.is_empty() || resource == "<tractor>" || resource == "<playlist>" {
        return None;
    }
    let mut path = PathBuf::from(&resource);
    if path.is_relative() {
        path = cx.base.join(path);
    }
    let key = path.to_string_lossy().into_owned();
    if let Some(&id) = cx.media_by_key.get(&key) {
        return Some(Source { media: id, text, speed });
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| resource.clone());
    let mut m = match media::probe(&path) {
        Ok(m) => m,
        Err(_) => {
            if !path.exists() {
                cx.missing.push(name.clone());
            }
            Media {
                id: 0,
                name: name.clone(),
                path: Some(key.clone()),
                kind: media::kind_for_path(&path).unwrap_or(MediaKind::Video),
                duration: 10.0,
                duration_known: false,
                width: 0,
                height: 0,
                has_audio: true,
                color: [0, 0, 0, 255],
            }
        }
    };
    if m.kind == MediaKind::Image {
        m.has_audio = false;
    } else if !m.duration_known {
        if let Some(l) = len {
            m.duration = l;
            m.duration_known = true;
        }
    }
    let id = p.add_media(m);
    cx.media_by_key.insert(key, id);
    Some(Source { media: id, text, speed })
}

pub fn import(path: &Path) -> Result<ImportReport, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let doc = Document::parse(&text).map_err(|e| format!("fichier XML illisible ({e})"))?;
    let root = doc.root_element();
    if !root.has_tag_name("mlt") {
        return Err("ce fichier n'est pas un projet MLT / Shotcut".into());
    }
    let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let base = root.attribute("root").map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or(dir);

    // Picture size and frame rate.
    let mut p = Project::new(Format::Landscape);
    p.media.clear();
    p.tracks.clear();
    if let Some(prof) = root.children().find(|c| c.has_tag_name("profile")) {
        let w = prof.attribute("width").and_then(|v| v.parse().ok()).unwrap_or(1920u32);
        let h = prof.attribute("height").and_then(|v| v.parse().ok()).unwrap_or(1080u32);
        let num = prof.attribute("frame_rate_num").and_then(|v| v.parse::<f64>().ok()).unwrap_or(25.0);
        let den = prof.attribute("frame_rate_den").and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0).max(1.0);
        let r = w as f32 / h.max(1) as f32;
        p.format = if r > 1.55 { Format::Landscape } else if r > 1.15 { Format::Classic } else if r > 0.85 { Format::Square } else { Format::Portrait };
        p.width = w.max(16);
        p.height = h.max(16);
        p.fps = (num / den).clamp(1.0, 240.0);
    }
    p.name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Projet importé".into());
    let fps = p.fps;
    let frame = 1.0 / fps;

    let mut by_id = HashMap::new();
    for n in root.descendants().filter(|n| n.is_element()) {
        if let Some(id) = n.attribute("id") {
            by_id.insert(id, n);
        }
    }
    let mut cx = Ctx { base, fps, height: p.height, by_id, media_by_key: HashMap::new(), missing: Vec::new() };

    // The main tractor: one that no entry or track refers to (the last such one).
    let referenced: Vec<&str> = root
        .descendants()
        .filter(|n| n.has_tag_name("entry") || n.has_tag_name("track"))
        .filter_map(|n| n.attribute("producer"))
        .collect();
    let main = root
        .children()
        .filter(|n| n.has_tag_name("tractor"))
        .filter(|n| n.attribute("id").map(|id| !referenced.contains(&id)).unwrap_or(true))
        .last()
        .ok_or("aucune frise trouvée dans ce projet")?;

    // Tracks.
    let mut video = Vec::new();
    let mut audio = Vec::new();
    let multitrack = main.children().find(|c| c.has_tag_name("multitrack")).unwrap_or(main);
    for t in multitrack.children().filter(|c| c.has_tag_name("track")) {
        let Some(pid) = t.attribute("producer") else { continue };
        let Some(pl) = cx.by_id.get(pid).copied() else { continue };
        if !pl.has_tag_name("playlist") {
            continue; // e.g. the black background producer
        }
        let pp = props(pl);
        // Shotcut's black background layer is not a real track.
        let only_color = pl.children().filter(|c| c.has_tag_name("entry")).all(|e| {
            e.attribute("producer")
                .and_then(|id| cx.by_id.get(id))
                .map(|n| matches!(props(*n).get("mlt_service").map(|s| s.as_str()), Some("color" | "colour")))
                .unwrap_or(false)
        });
        let tagged = pp.contains_key("shotcut:video") || pp.contains_key("shotcut:audio");
        if pid == "background" || (only_color && !tagged && video.is_empty() && audio.is_empty()) {
            continue;
        }
        let is_audio = t.attribute("hide") == Some("video") || pp.get("shotcut:audio").map(|v| v == "1").unwrap_or(false);
        let name = pp.get("shotcut:name").cloned();
        let hidden = t.attribute("hide") == Some("both") || pp.get("hide").map(|v| v == "1").unwrap_or(false);
        let muted = t.attribute("hide") == Some("audio") && is_audio;
        if is_audio {
            audio.push((pl, name, muted));
        } else {
            video.push((pl, name, hidden));
        }
    }
    if video.is_empty() && audio.is_empty() {
        return Err("aucune piste trouvée dans ce projet".into());
    }

    let mut layout: Vec<(Node, usize)> = Vec::new();
    for (k, (pl, name, hidden)) in video.iter().enumerate() {
        p.tracks.push(Track {
            name: name.clone().unwrap_or_else(|| if k == 0 { "Vidéo".into() } else { format!("Vidéo {}", k + 1) }),
            kind: TrackKind::Video,
            muted: false,
            hidden: *hidden,
            locked: false,
        });
        layout.push((*pl, p.tracks.len() - 1));
    }
    if video.is_empty() {
        p.tracks.push(Track { name: "Vidéo".into(), kind: TrackKind::Video, muted: false, hidden: false, locked: false });
    }
    // A titles track above the pictures, for text found in the project (and to match the usual layout).
    p.tracks.push(Track { name: "Titres".into(), kind: TrackKind::Video, muted: false, hidden: false, locked: false });
    for (k, (pl, name, muted)) in audio.iter().enumerate() {
        p.tracks.push(Track {
            name: name.clone().unwrap_or_else(|| if k == 0 { "Son".into() } else { format!("Son {}", k + 1) }),
            kind: TrackKind::Audio,
            muted: *muted,
            hidden: false,
            locked: false,
        });
        layout.push((*pl, p.tracks.len() - 1));
    }
    if audio.is_empty() {
        p.tracks.push(Track { name: "Son".into(), kind: TrackKind::Audio, muted: false, hidden: false, locked: false });
    }

    // Clips.
    let mut gaps_on_main = false;
    let mut transitions = 0;
    let mut skipped_filters = 0;
    for (pl, track) in layout {
        let mut t = 0.0f64;
        let mut last: Option<u64> = None;
        let mut pending: Option<f64> = None;
        let mut seen_clip = false;
        for e in pl.children().filter(|c| c.is_element()) {
            if e.has_tag_name("blank") {
                let d = e.attribute("length").and_then(|l| parse_time(l, fps)).unwrap_or(0.0);
                if track == MAIN_TRACK && seen_clip && d > 0.0 {
                    gaps_on_main = true;
                }
                if track == MAIN_TRACK && !seen_clip && d > 0.0 {
                    gaps_on_main = true;
                }
                t += d;
                last = None;
                continue;
            }
            if !e.has_tag_name("entry") {
                continue;
            }
            let Some(node) = e.attribute("producer").and_then(|id| cx.by_id.get(id).copied()) else { continue };
            let np = props(node);
            let len = np.get("length").and_then(|l| parse_time(l, fps));
            let inn = e.attribute("in").and_then(|v| parse_time(v, fps)).unwrap_or(0.0);
            let out = e.attribute("out").and_then(|v| parse_time(v, fps)).or(len.map(|l| l - frame)).unwrap_or(inn + 5.0 - frame);
            let dur = (out - inn + frame).max(frame);
            if node.has_tag_name("tractor") {
                // A transition between the previous and the next clip.
                if let Some(prev) = last.and_then(|id| p.clip_mut(id)) {
                    prev.src_out += dur * prev.speed;
                }
                pending = Some(dur);
                transitions += 1;
                t += dur;
                continue;
            }
            let Some(src) = source_for(&mut p, &mut cx, node) else {
                t += dur;
                continue;
            };
            skipped_filters += e
                .children()
                .chain(node.children())
                .filter(|c| c.has_tag_name("filter"))
                .filter(|f| !matches!(props(*f).get("mlt_service").map(|s| s.as_str()), Some("dynamictext" | "qtext" | "richtext" | "text")))
                .count();
            let entry_text = text_of(e, cx.height);
            let id = p.new_id();
            let mut c = Clip {
                id,
                media: src.media,
                track,
                start: t,
                src_in: inn * src.speed,
                src_out: (inn + dur) * src.speed,
                speed: src.speed,
                volume: 1.0,
                muted: false,
                fade_in: 0.0,
                fade_out: 0.0,
                transition: TransitionKind::Dissolve,
                transition_len: 0.0,
                filters: Vec::new(),
                text: src.text,
                look: None,
                pitch: 0.0,
                pitch_voice_only: false,
                zooms: Vec::new(),
            };
            if let Some(st) = entry_text {
                // Text over a regular clip: keep the clip, and put the text above it on a titles track.
                let tid = p.add_media(Media { id: 0, name: "Titre".into(), path: None, kind: MediaKind::Title, duration: 3600.0, duration_known: true, width: 0, height: 0, has_audio: false, color: [0; 4] });
                let tt = ensure_titles_track(&mut p);
                let nid = p.new_id();
                let mut tc = c.clone();
                tc.id = nid;
                tc.media = tid;
                tc.track = tt;
                tc.src_in = 0.0;
                tc.src_out = dur;
                tc.speed = 1.0;
                tc.text = Some(st);
                p.clips.push(tc);
            }
            if let Some(d) = pending.take() {
                c.start = t - d;
                c.src_in = (c.src_in - d * c.speed).max(0.0);
                c.transition_len = d;
            }
            last = Some(id);
            seen_clip = true;
            t += dur;
            p.clips.push(c);
        }
    }

    // Files listed in the project's bin but not placed yet.
    if let Some(bin) = cx.by_id.get("main_bin").copied() {
        for e in bin.children().filter(|c| c.has_tag_name("entry")) {
            if let Some(node) = e.attribute("producer").and_then(|id| cx.by_id.get(id).copied()) {
                if !node.has_tag_name("tractor") {
                    let _ = source_for(&mut p, &mut cx, node);
                }
            }
        }
    }

    p.magnetic = !gaps_on_main;
    if p.magnetic {
        p.pack();
    }

    let mut notes = Vec::new();
    notes.push(format!("{} clip(s), {} piste(s), {} transition(s)", p.clips.len(), p.tracks.len(), transitions));
    if !cx.missing.is_empty() {
        cx.missing.sort();
        cx.missing.dedup();
        notes.push(format!("fichiers introuvables : {}", cx.missing.join(", ")));
    }
    if skipped_filters > 0 {
        notes.push(format!("{skipped_filters} filtre(s) d'origine non repris (couleurs, effets…)"));
    }
    if gaps_on_main {
        notes.push("le projet contient des espaces vides : l'aimant est désactivé".into());
    }
    Ok(ImportReport { project: p, notes })
}

fn ensure_titles_track(p: &mut Project) -> usize {
    if let Some(i) = (0..p.tracks.len()).rev().find(|&i| p.tracks[i].kind == TrackKind::Video && i != MAIN_TRACK && p.tracks[i].name == "Titres") {
        return i;
    }
    // Insert just after the last video track so audio tracks keep their order.
    let pos = (0..p.tracks.len()).filter(|&i| p.tracks[i].kind == TrackKind::Video).max().map(|i| i + 1).unwrap_or(0);
    p.tracks.insert(pos, Track { name: "Titres".into(), kind: TrackKind::Video, muted: false, hidden: false, locked: false });
    for c in &mut p.clips {
        if c.track >= pos {
            c.track += 1;
        }
    }
    pos
}
