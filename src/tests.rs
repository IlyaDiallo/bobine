//! Checks of the editing logic and the picture engine.

use crate::export::{self, Codec, ExportSettings};
use crate::media::MediaStore;
use crate::model::*;
use crate::render::{self, TextRenderer};

/// Exports only the sound of a saved project, to check the mix. Run with:
/// BOBINE_PROJECT=... BOBINE_OUT=....wav cargo test -- --ignored project_sound_mix --nocapture
#[test]
#[ignore]
fn project_sound_mix() {
    let path = std::env::var("BOBINE_PROJECT").unwrap();
    let out = std::env::var("BOBINE_OUT").unwrap();
    let p: Project = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let with_video = std::env::var("BOBINE_WITH_VIDEO").is_ok();
    let first = if with_video { 1 } else { 0 };
    let parts = crate::mix::parts(&p, 0.0, p.duration());
    let g = crate::mix::graph(&parts, first);
    let tools = crate::media::tools().unwrap();
    let mut cmd = std::process::Command::new(&tools.ffmpeg);
    cmd.args(["-y", "-v", "warning"]);
    if with_video {
        cmd.args(["-f", "lavfi", "-i", "color=size=160x90:rate=25"]);
    }
    cmd.args(&g.args);
    if with_video {
        cmd.args(["-map", "0:v", "-c:v", "libx264"]);
    }
    cmd.args(["-t", &format!("{:.3}", p.duration())]).arg(&out);
    println!("{} inputs, duration {:.2}", parts.len(), p.duration());
    for f in parts.iter().take(4) {
        println!("FILTER {}", f.chain);
    }
    let o = cmd.output().unwrap();
    println!("STATUS {} {}", o.status, String::from_utf8_lossy(&o.stderr));
}

/// Full export of a saved project at a small size; prints the length of the sound in the result.
#[test]
#[ignore]
fn project_export_sound() {
    let path = std::env::var("BOBINE_PROJECT").unwrap();
    let out = std::env::var("BOBINE_OUT").unwrap();
    let p: Project = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let end = p.duration();
    let s = ExportSettings { path: out.clone(), width: 160, height: 90, fps: 25.0, codec: Codec::H264, crf: 30, audio_kbps: 96, start: 0.0, end };
    let job = export::start(p, MediaStore::new(TextRenderer::new()), s, eframe::egui::Context::default());
    while job.status() == export::JobStatus::Running {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if let export::JobStatus::Failed(e) = job.status() {
        panic!("{e}");
    }
    let tools = crate::media::tools().unwrap();
    let o = std::process::Command::new(&tools.ffprobe).args(["-v", "error", "-show_entries", "stream=codec_type,duration", "-of", "compact"]).arg(&out).output().unwrap();
    println!("RESULT {}", String::from_utf8_lossy(&o.stdout));
}

/// Tests that save the settings file take turns (they share it).
fn settings_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn color_media(p: &mut Project, rgb: [u8; 3]) -> u64 {
    p.add_media(Media {
        id: 0,
        name: "c".into(),
        path: None,
        kind: MediaKind::Color,
        duration: 3600.0,
        duration_known: true,
        width: 0,
        height: 0,
        has_audio: false,
        color: [rgb[0], rgb[1], rgb[2], 255],
    })
}

fn three_clips() -> (Project, Vec<u64>) {
    let mut p = Project::new(Format::Landscape);
    let mut ids = vec![];
    for rgb in [[255, 0, 0], [0, 255, 0], [0, 0, 255]] {
        let m = color_media(&mut p, rgb);
        let end = p.track_end(MAIN_TRACK);
        let mut c = p.make_clip(m, MAIN_TRACK, end).unwrap();
        c.src_out = 4.0;
        ids.push(p.insert_clip(c));
    }
    (p, ids)
}

#[test]
fn magnetic_track_packs_and_splits() {
    let (mut p, ids) = three_clips();
    assert!((p.duration() - 12.0).abs() < 1e-9);
    let right = p.split(ids[1], 6.0).expect("split");
    assert!((p.clip(ids[1]).unwrap().end() - 6.0).abs() < 1e-9);
    assert!((p.clip(right).unwrap().start - 6.0).abs() < 1e-9);
    p.remove_clip(right, true);
    assert!((p.duration() - 10.0).abs() < 1e-9, "gap closed: {}", p.duration());
    assert!((p.clip(ids[2]).unwrap().start - 6.0).abs() < 1e-9);
}

#[test]
fn transitions_overlap_and_blend() {
    let (mut p, ids) = three_clips();
    p.clip_mut(ids[1]).unwrap().transition_len = 1.0;
    p.pack();
    assert!((p.clip(ids[1]).unwrap().start - 3.0).abs() < 1e-9);
    let text = TextRenderer::new();
    let mut store = MediaStore::new(text.clone());
    let img = render::render_frame(&p, 3.5, 64, 36, &mut store, &text);
    let px = img.get_pixel(32, 18);
    assert!(px[0] > 90 && px[1] > 90, "half red half green: {px:?}");
}

#[test]
fn filters_and_titles_render() {
    let (mut p, ids) = three_clips();
    p.clip_mut(ids[0]).unwrap().filters.push(Filter { kind: FilterKind::Grayscale, enabled: true, value: 1.0, keyframes: vec![] });
    let t = p.add_media(Media { id: 0, name: "t".into(), path: None, kind: MediaKind::Title, duration: 3600.0, duration_known: true, width: 0, height: 0, has_audio: false, color: [0; 4] });
    let mut tc = p.make_clip(t, 1, 0.0).unwrap();
    tc.text = Some(TextStyle { text: "Bonjour".into(), size: 0.3, color: [255, 255, 0, 255], shadow: false, ..Default::default() });
    p.insert_clip(tc);
    let text = TextRenderer::new();
    let mut store = MediaStore::new(text.clone());
    let img = render::render_frame(&p, 1.0, 320, 180, &mut store, &text);
    let gray = img.get_pixel(5, 5);
    assert!(gray[0] == gray[1] && gray[1] == gray[2], "grayscale corner: {gray:?}");
    assert!(img.pixels().any(|px| px[0] > 200 && px[1] > 200 && px[2] < 80), "yellow title drawn");
}

#[test]
fn keyframes_interpolate() {
    let mut f = Filter::new(FilterKind::Zoom);
    f.set_keyframe(0.0, 1.0, 0.01);
    f.set_keyframe(2.0, 2.0, 0.01);
    assert!((f.value_at(1.0) - 1.5).abs() < 1e-6);
}

#[test]
fn png_sequence_export_writes_frames() {
    let (p, _) = three_clips();
    let dir = std::env::temp_dir().join(format!("bobine-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let s = ExportSettings { path: dir.to_string_lossy().into_owned(), width: 64, height: 36, fps: 10.0, codec: Codec::PngSequence, crf: 20, audio_kbps: 128, start: 0.0, end: 0.5 };
    let job = export::start(p, MediaStore::new(TextRenderer::new()), s, eframe::egui::Context::default());
    for _ in 0..200 {
        if job.status() != export::JobStatus::Running {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(job.status() == export::JobStatus::Done);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 5);
    let _ = std::fs::remove_dir_all(&dir);
}

const SAMPLE_MLT: &str = r#"<?xml version="1.0" standalone="no"?>
<mlt LC_NUMERIC="C" version="7.0.0" title="Shotcut" producer="main_bin">
  <profile description="HD 1080p 25 fps" width="1920" height="1080" progressive="1" sample_aspect_num="1" sample_aspect_den="1" display_aspect_num="16" display_aspect_den="9" frame_rate_num="25" frame_rate_den="1" colorspace="709"/>
  <producer id="producer0" in="00:00:00.000" out="00:00:09.960">
    <property name="length">00:00:10.000</property>
    <property name="resource">clips/plage.mp4</property>
    <property name="mlt_service">avformat-novalidate</property>
  </producer>
  <playlist id="main_bin">
    <property name="xml_retain">1</property>
    <entry producer="producer0" in="00:00:00.000" out="00:00:09.960"/>
  </playlist>
  <producer id="black" in="00:00:00.000" out="00:00:20.000">
    <property name="length">00:00:20.040</property>
    <property name="resource">0</property>
    <property name="mlt_service">color</property>
  </producer>
  <playlist id="background">
    <entry producer="black" in="00:00:00.000" out="00:00:20.000"/>
  </playlist>
  <producer id="producer1" in="00:00:00.000" out="00:00:03.960">
    <property name="length">00:00:04.000</property>
    <property name="resource">#ff2040a0</property>
    <property name="mlt_service">color</property>
  </producer>
  <producer id="producer2" in="00:00:00.000" out="00:00:09.960">
    <property name="length">00:00:10.000</property>
    <property name="resource">clips/plage.mp4</property>
    <property name="mlt_service">avformat-novalidate</property>
  </producer>
  <tractor id="tractor0" in="00:00:00.000" out="00:00:00.960">
    <property name="shotcut:transition">lumaMix</property>
    <track producer="producer1" in="00:00:03.000" out="00:00:03.960"/>
    <track producer="producer2" in="00:00:00.000" out="00:00:00.960"/>
    <transition id="transition0"><property name="mlt_service">luma</property></transition>
  </tractor>
  <playlist id="playlist0">
    <property name="shotcut:video">1</property>
    <property name="shotcut:name">V1</property>
    <entry producer="producer1" in="00:00:00.000" out="00:00:02.960"/>
    <entry producer="tractor0" in="00:00:00.000" out="00:00:00.960"/>
    <entry producer="producer2" in="00:00:01.000" out="00:00:05.960"/>
  </playlist>
  <producer id="producer3" in="00:00:00.000" out="03:59:59.960">
    <property name="length">04:00:00.000</property>
    <property name="resource">#00000000</property>
    <property name="mlt_service">color</property>
    <filter id="filter0">
      <property name="argument">Bonjour Shotcut</property>
      <property name="mlt_service">dynamictext</property>
      <property name="fgcolour">#ffffff00</property>
      <property name="size">108</property>
      <property name="valign">bottom</property>
    </filter>
  </producer>
  <playlist id="playlist1">
    <property name="shotcut:video">1</property>
    <property name="shotcut:name">V2</property>
    <blank length="00:00:01.000"/>
    <entry producer="producer3" in="00:00:00.000" out="00:00:01.960"/>
  </playlist>
  <producer id="producer4" in="00:00:00.000" out="00:01:00.000">
    <property name="length">1500</property>
    <property name="resource">musique.mp3</property>
    <property name="mlt_service">avformat-novalidate</property>
  </producer>
  <playlist id="playlist2">
    <property name="shotcut:audio">1</property>
    <property name="shotcut:name">A1</property>
    <entry producer="producer4" in="0" out="249"/>
  </playlist>
  <tractor id="tractor1" title="Shotcut" in="00:00:00.000" out="00:00:08.960">
    <property name="shotcut">1</property>
    <track producer="background"/>
    <track producer="playlist0"/>
    <track producer="playlist1"/>
    <track producer="playlist2" hide="video"/>
    <transition id="transition1"><property name="mlt_service">mix</property></transition>
  </tractor>
</mlt>
"#;

#[test]
fn imports_shotcut_mlt_project() {
    let dir = std::env::temp_dir().join(format!("bobine-mlt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("vacances.mlt");
    std::fs::write(&path, SAMPLE_MLT).unwrap();
    let rep = crate::mlt::import(&path).expect("import");
    let p = rep.project;
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!((p.width, p.height), (1920, 1080));
    assert!((p.fps - 25.0).abs() < 1e-9);
    let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, vec!["V1", "V2", "Titres", "A1"]);
    let main: Vec<&Clip> = { let mut v: Vec<&Clip> = p.clips.iter().filter(|c| c.track == MAIN_TRACK).collect(); v.sort_by(|a, b| a.start.total_cmp(&b.start)); v };
    assert_eq!(main.len(), 2);
    // color 3 s + 1 s transition + 5 s clip = 9 s, the two overlapping by 1 s
    assert!((main[0].duration() - 4.0).abs() < 1e-6, "first {}", main[0].duration());
    assert!((main[1].start - 3.0).abs() < 1e-6, "second starts {}", main[1].start);
    assert!((main[1].transition_len - 1.0).abs() < 1e-6);
    assert!((p.duration() - 10.0).abs() < 1e-6, "total {}", p.duration());
    let title = p.clips.iter().find(|c| c.text.is_some()).expect("title");
    assert_eq!(title.text.as_ref().unwrap().text, "Bonjour Shotcut");
    assert_eq!(title.text.as_ref().unwrap().pos, TextPos::Bottom);
    assert!((title.start - 1.0).abs() < 1e-6);
    let music = p.clips.iter().find(|c| p.tracks[c.track].kind == TrackKind::Audio).expect("audio");
    assert!((music.duration() - 10.0).abs() < 1e-6);
    assert!(p.media.iter().any(|m| m.kind == MediaKind::Color && m.color == [0x20, 0x40, 0xa0, 255]));
    assert!(rep.notes.iter().any(|n| n.contains("plage.mp4")), "missing files reported: {:?}", rep.notes);
}

/// Downloads FFmpeg into a temporary folder, then decodes and exports a real video with it.
/// Run with: cargo test -- --ignored ffmpeg
#[test]
#[ignore]
fn ffmpeg_install_decode_and_export() {
    let dir = std::env::temp_dir().join("bobine-ffmpeg-test");
    std::env::set_var("BOBINE_DATA_DIR", &dir);
    let st = crate::ffmpeg_install::start(|| {});
    loop {
        let s = st.lock().unwrap().clone();
        match s {
            crate::ffmpeg_install::InstallState::Done => break,
            crate::ffmpeg_install::InstallState::Failed(e) => panic!("install failed: {e}"),
            _ => std::thread::sleep(std::time::Duration::from_millis(500)),
        }
    }
    let tools = crate::media::refresh_tools().expect("ffmpeg detected");
    assert!(tools.ffmpeg.starts_with(&*dir.to_string_lossy()));
    // A 3 s test video with sound.
    let clip = dir.join("test.mp4");
    let ok = std::process::Command::new(&tools.ffmpeg)
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=25", "-f", "lavfi", "-i", "sine=frequency=440", "-t", "3", "-pix_fmt", "yuv420p"])
        .arg(&clip)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let m = crate::media::probe(&clip).unwrap();
    assert!(m.duration_known && (m.duration - 3.0).abs() < 0.2 && m.has_audio, "probe {} {}", m.duration, m.has_audio);
    let mut p = Project::new(Format::Landscape);
    let id = p.add_media(m);
    let c = p.make_clip(id, MAIN_TRACK, 0.0).unwrap();
    p.insert_clip(c);
    let text = TextRenderer::new();
    let mut store = MediaStore::new(text.clone());
    let img = render::render_frame(&p, 1.0, 160, 90, &mut store, &text);
    let distinct: std::collections::HashSet<[u8; 4]> = img.pixels().map(|p| p.0).collect();
    assert!(distinct.len() > 20, "real video picture decoded");
    let out = dir.join("export.mp4");
    let s = ExportSettings { path: out.to_string_lossy().into_owned(), width: 320, height: 180, fps: 25.0, codec: Codec::H264, crf: 28, audio_kbps: 128, start: 0.0, end: 2.0 };
    let job = export::start(p, MediaStore::new(TextRenderer::new()), s, eframe::egui::Context::default());
    while job.status() == export::JobStatus::Running {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(job.status() == export::JobStatus::Done, "{:?}", match job.status() { export::JobStatus::Failed(e) => e, _ => String::new() });
    let back = crate::media::probe(&out).unwrap();
    assert!((back.duration - 2.0).abs() < 0.3 && back.has_audio, "exported {} {}", back.duration, back.has_audio);
    let _ = std::fs::remove_dir_all(&dir);
}

fn frame_at(app: &mut crate::app::App, ctx: &eframe::egui::Context, w: f32, h: f32, t: f64) {
    use eframe::egui;
    let mut input = egui::RawInput::default();
    input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h)));
    input.time = Some(t);
    input.focused = true;
    let mut out = ctx.run_ui(input, |ui| app.draw(ui));
    out.textures_delta.clear();
}

#[test]
fn survives_tiny_and_restored_window() {
    let _turn = settings_lock();
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = eframe::egui::Context::default();
    for level in [crate::features::Level::Beginner, crate::features::Level::Expert] {
        let opts = crate::LaunchOptions { screenshot: None, demo: true, level: Some(level), open: None };
        let mut app = crate::app::App::with_context(&ctx, opts);
        let mut t = 0.0;
        for (w, h) in [(1440.0, 880.0), (0.0, 0.0), (1.0, 1.0), (200.0, 120.0), (640.0, 400.0), (1440.0, 880.0), (0.0, 0.0), (1440.0, 880.0)] {
            for _ in 0..3 {
                t += 0.016;
                frame_at(&mut app, &ctx, w, h, t);
            }
        }
    }
}

/// Plays 1.5 s of a nearly silent mix through the sound output and checks the clock follows.
/// Needs FFmpeg (installed by the app). Run with: cargo test -- --ignored preview_sound
#[test]
#[ignore]
fn preview_sound_clock_follows() {
    let tools = crate::media::tools().expect("ffmpeg");
    let dir = std::env::temp_dir().join(format!("bobine-sound-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("bip.wav");
    assert!(std::process::Command::new(&tools.ffmpeg)
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=3"])
        .arg(&wav)
        .status()
        .unwrap()
        .success());
    let mut p = Project::new(Format::Landscape);
    let id = p.add_media(crate::media::probe(&wav).unwrap());
    let mut c = p.make_clip(id, 2, 0.0).unwrap();
    c.volume = 0.01;
    p.insert_clip(c);
    let pb = crate::audio::play_project(&p, 0.5, p.duration()).expect("playback");
    let t0 = std::time::Instant::now();
    while pb.waiting() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    std::thread::sleep(std::time::Duration::from_millis(1000));
    let clock = pb.clock().expect("clock running");
    let wall = t0.elapsed().as_secs_f64();
    eprintln!("clock {clock:.3} wall {wall:.3}");
    assert!(clock > 0.6 && clock <= wall + 0.05, "clock {clock} wall {wall}");
    let file = crate::audio::play_file(&wav.to_string_lossy(), 2.8, None).expect("file playback");
    std::thread::sleep(std::time::Duration::from_millis(1200));
    assert!(file.finished(), "short file finished");
    drop(pb);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Imports a real video through the window's import path; the window must keep drawing meanwhile.
/// Needs FFmpeg. Run with: cargo test -- --ignored import_video
#[test]
#[ignore]
fn import_video_in_background() {
    let _turn = settings_lock();
    let tools = crate::media::tools().expect("ffmpeg");
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test2"));
    let dir = std::env::temp_dir().join(format!("bobine-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let vid = dir.join("film.mp4");
    let png = dir.join("photo.png");
    assert!(std::process::Command::new(&tools.ffmpeg)
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc=size=1920x1080:rate=25", "-f", "lavfi", "-i", "sine", "-t", "4", "-pix_fmt", "yuv420p"])
        .arg(&vid)
        .status()
        .unwrap()
        .success());
    image::RgbaImage::from_pixel(4000, 3000, image::Rgba([200, 30, 30, 255])).save(&png).unwrap();
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: None, open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.import_paths(vec![vid.clone(), png.clone()]);
    let mut t = 0.0;
    let start = std::time::Instant::now();
    let mut slowest = 0.0f64;
    while start.elapsed().as_secs_f64() < 10.0 {
        let f0 = std::time::Instant::now();
        t += 0.016;
        frame_at(&mut app, &ctx, 1440.0, 880.0, t);
        slowest = slowest.max(f0.elapsed().as_secs_f64());
        if app.p.media.len() == 2 && app.thumbs.len() == 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    eprintln!("media {} thumbs {} slowest frame {:.3}s", app.p.media.len(), app.thumbs.len(), slowest);
    assert_eq!(app.p.media.len(), 2);
    assert_eq!(app.thumbs.len(), 2);
    let m = app.p.media.iter().find(|m| m.kind == MediaKind::Video).unwrap();
    assert!(m.duration_known && m.has_audio);
    let id = m.id;
    app.add_to_timeline(id, None);
    for _ in 0..5 {
        t += 0.016;
        frame_at(&mut app, &ctx, 1440.0, 880.0, t);
    }
    assert!(slowest < 0.5, "a frame took {slowest}s");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Clicks the exact middle of a file's "Voir" button, then drags a card onto the timeline.
#[test]
fn file_card_buttons_click_in_the_middle_and_cards_drag() {
    let _turn = settings_lock();
    use eframe::egui;
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: true, level: Some(crate::features::Level::Beginner), open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    let mut t = 0.0;
    let mut step = |app: &mut crate::app::App, events: Vec<egui::Event>| {
        t += 0.016;
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 854.0)));
        input.time = Some(t);
        input.focused = true;
        input.events = events;
        app.test_rects.clear();
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    for _ in 0..5 {
        step(&mut app, vec![]);
    }
    let find = |app: &crate::app::App, k: &str| app.test_rects.iter().find(|(n, _)| n.starts_with(k)).cloned().expect(k);
    let (name, voir) = find(&app, "voir");
    let id: u64 = name[4..].parse().unwrap();
    let c = voir.center();
    let btn = |pressed| egui::Event::PointerButton { pos: c, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    step(&mut app, vec![egui::Event::PointerMoved(c)]);
    step(&mut app, vec![btn(true)]);
    step(&mut app, vec![btn(false)]);
    step(&mut app, vec![]);
    assert_eq!(app.src_media, Some(id), "middle of the Voir button must open the preview");

    // Drag a card by its name area onto the video track.
    let (_, card) = find(&app, "card");
    let clips = app.p.clips.len();
    let from = egui::pos2(card.right() - 20.0, card.top() + 14.0);
    let to = egui::pos2(1100.0, 670.0);
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    step(&mut app, vec![egui::Event::PointerMoved(from)]);
    step(&mut app, vec![ev(from, true)]);
    for i in 1..=12 {
        let p = from + (to - from) * (i as f32 / 12.0);
        step(&mut app, vec![egui::Event::PointerMoved(p)]);
    }
    step(&mut app, vec![ev(to, false)]);
    step(&mut app, vec![]);
    assert_eq!(app.p.clips.len(), clips + 1, "dropping a card on the timeline adds a clip");
}

/// Picture on the Vidéo track, one long sound under it on the Son track (track 2).
fn picture_and_sound() -> (Project, Vec<u64>, u64) {
    let (mut p, ids) = three_clips();
    let m = color_media(&mut p, [9, 9, 9]);
    let mut s = p.make_clip(m, 2, 0.0).unwrap();
    s.src_out = 12.0;
    let sid = p.insert_clip(s);
    (p, ids, sid)
}

#[test]
fn deleting_on_one_track_keeps_sound_in_sync() {
    // Only the picture is removed: a black gap stays, nothing after it moves.
    let (mut p, ids, sid) = picture_and_sound();
    assert_eq!(p.delete_clips(&[ids[1]]), 0.0);
    assert!((p.clip(ids[2]).unwrap().start - 8.0).abs() < 1e-9, "the rest must not move");
    assert!((p.clip(sid).unwrap().start).abs() < 1e-9);
    assert!((p.duration() - 12.0).abs() < 1e-9);
    assert!(p.clips.iter().any(|c| c.track == MAIN_TRACK && p.media(c.media).map(|m| m.name == "Noir").unwrap_or(false)), "black gap");

    // Same passage cut and removed on every track: the rest moves left, still in sync.
    let (mut p, ids, sid) = picture_and_sound();
    let s2 = p.split(sid, 4.0).unwrap();
    let s3 = p.split(s2, 8.0).unwrap();
    let closed = p.delete_clips(&[ids[1], s2]);
    assert!((closed - 4.0).abs() < 1e-9, "closed {closed}");
    assert!((p.clip(ids[2]).unwrap().start - 4.0).abs() < 1e-9);
    assert!((p.clip(s3).unwrap().start - 4.0).abs() < 1e-9);
    assert!((p.duration() - 8.0).abs() < 1e-9);

    // A film with picture only: deleting still closes the gap as before.
    let (mut p, ids) = three_clips();
    assert!((p.delete_clips(&[ids[1]]) - 4.0).abs() < 1e-9);
    assert!((p.duration() - 8.0).abs() < 1e-9);
}

#[test]
fn settings_apply_to_every_selected_clip() {
    let _turn = settings_lock();
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: Some(crate::features::Level::Beginner), open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    let (p, ids, sid) = picture_and_sound();
    app.p = p;
    app.s.all_tracks = true;
    // "Toutes les pistes": clicking a clip of the full-length sound picks the pictures inside it.
    app.select_clip(sid, false);
    assert_eq!(app.selection().len(), 4);
    // Ctrl + clic removes one.
    app.select_clip(ids[0], true);
    assert_eq!(app.selection().len(), 3);
    let before = app.p.clip(sid).unwrap().clone();
    let mut after = before.clone();
    after.fade_in = 1.0;
    after.fade_out = 1.5;
    app.commit_clip(after.clone(), "test");
    app.apply_to_others(&before, &after);
    for id in [ids[1], ids[2]] {
        let c = app.p.clip(id).unwrap();
        assert_eq!((c.fade_in, c.fade_out), (1.0, 1.5));
    }
    assert_eq!(app.p.clip(ids[0]).unwrap().fade_in, 0.0, "not selected, untouched");
    // Deleting all three tracks' content in 4..12 closes nothing (the sound starts at 0) but keeps sync.
    app.delete_selected(true);
    assert!(app.selection().is_empty());
}

#[test]
fn copy_paste_keeps_spacing_and_tracks() {
    let _turn = settings_lock();
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: Some(crate::features::Level::Beginner), open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    let (p, ids, sid) = picture_and_sound();
    app.p = p;
    app.s.all_tracks = false;
    app.select_clip(ids[2], false);
    app.select_clip(sid, true);
    assert!(app.copy_selected());
    app.t = 12.0;
    app.paste();
    let pasted = app.selection();
    assert_eq!(pasted.len(), 2);
    let sound = pasted.iter().map(|id| app.p.clip(*id).unwrap()).find(|c| c.track == 2).expect("sound pasted on the Son track");
    let pic = pasted.iter().map(|id| app.p.clip(*id).unwrap()).find(|c| c.track == MAIN_TRACK).expect("picture pasted on the Vidéo track");
    assert!((sound.start - 12.0).abs() < 1e-9, "sound at {}", sound.start);
    // The magnetic Vidéo track has no holes: the picture joins the end of the film (12 s).
    assert!((pic.start - 12.0).abs() < 1e-9, "picture at {}", pic.start);
}

/// Records one second from the microphone (Linux, ALSA). Run with: cargo test -- --ignored microphone
#[test]
#[ignore]
fn microphone_records_a_wav() {
    let path = std::env::temp_dir().join(format!("bobine-micro-{}.wav", std::process::id()));
    let r = crate::audio::record(path.clone()).expect("microphone opens");
    std::thread::sleep(std::time::Duration::from_millis(1000));
    r.stop();
    let mut result = None;
    for _ in 0..40 {
        if let Some(x) = r.take_result() {
            result = Some(x);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let secs = r.seconds();
    let out = result.expect("finished").expect("recorded");
    let len = std::fs::metadata(&out).unwrap().len();
    let probe = crate::media::probe(&out);
    std::fs::remove_file(&out).ok();
    println!("RESULT seconds={secs:.2} bytes={len} probe={:?}", probe.as_ref().map(|m| (m.kind, m.duration)));
    assert!(secs > 0.7 && secs < 1.5);
    assert!(len > 44 + 48_000);
    let m = probe.expect("probe");
    assert_eq!(m.kind, MediaKind::Audio);
    assert!((m.duration - secs).abs() < 0.1);
}

/// Imports a real Shotcut project and draws a frame where an animation shows.
/// Run with: BOBINE_MLT=/path/project.mlt BOBINE_OUT=/path/frame.png cargo test -- --ignored real_mlt --nocapture
#[test]
#[ignore]
fn real_mlt_project_kinds_and_animation() {
    let path = std::env::var("BOBINE_MLT").expect("BOBINE_MLT");
    let r = crate::mlt::import(std::path::Path::new(&path)).expect("import");
    let p = &r.project;
    for n in &r.notes {
        println!("NOTE {n}");
    }
    for m in &p.media {
        let uses: Vec<String> = p.clips.iter().filter(|c| c.media == m.id).map(|c| format!("{}@{:.2}", p.tracks[c.track].name, c.start)).collect();
        println!("MEDIA {:?} {} {:.2}s audio={} -> {}", m.kind, m.name, m.duration, m.has_audio, uses.join(", "));
    }
    let anim = p.clips.iter().find(|c| p.media(c.media).map(|m| m.kind == MediaKind::Animation).unwrap_or(false)).expect("an animation clip");
    let t = anim.start + anim.duration() * 0.5;
    let mut store = crate::media::MediaStore::new(crate::render::TextRenderer::new());
    let text = crate::render::TextRenderer::new();
    let started = std::time::Instant::now();
    let img = crate::render::render_frame(p, t, 960, 540, &mut store, &text);
    println!("FRAME at {t:.2}s in {:?}", started.elapsed());
    for k in 0..5 {
        let t0 = std::time::Instant::now();
        let _ = crate::render::render_frame(p, anim.start + 0.1 + k as f64 * 0.04, 960, 540, &mut store, &text);
        println!("next frame {:?}", t0.elapsed());
    }
    if let Ok(out) = std::env::var("BOBINE_OUT") {
        img.save(out).unwrap();
    }
    assert!(p.media.iter().filter(|m| m.name.ends_with(".mpeg")).all(|m| m.kind == MediaKind::Audio), "mpeg files hold sound only");
}

#[test]
fn glaxnimate_animation_draws_and_moves() {
    // A red square moving from left to right over 1 s (60 frames), on a transparent 200×100 canvas.
    let json = r##"{"assets":{"__type__":"Assets","colors":{"values":[]},"compositions":{"values":[{"__type__":"Composition",
        "animation":{"first_frame":0,"last_frame":60},"fps":60,"width":200,"height":100,"shapes":[
        {"__type__":"Layer","animation":{"first_frame":0,"last_frame":60},"opacity":{"value":1},"render":true,"shapes":[
          {"__type__":"Fill","color":{"value":"#ff0000"},"opacity":{"value":1}},
          {"__type__":"Rect","position":{"keyframes":[{"time":0,"value":{"x":20,"y":50}},{"time":60,"value":{"x":180,"y":50}}]},
           "size":{"value":{"width":20,"height":20}},"rounded":{"value":0}}],
          "transform":{"anchor_point":{"value":{"x":0,"y":0}},"position":{"value":{"x":0,"y":0}},"rotation":{"value":0},"scale":{"value":{"x":1,"y":1}}}}]}]}}}"##;
    let path = std::env::temp_dir().join(format!("bobine-anim-{}.rawr", std::process::id()));
    std::fs::write(&path, json).unwrap();
    let m = crate::media::probe(&path).expect("probe");
    std::fs::remove_file(&path).ok();
    assert_eq!(m.kind, MediaKind::Animation);
    assert!((m.duration - 1.0).abs() < 1e-9);
    let a = crate::anim::Animation::from_json(json).unwrap();
    let start = a.render(0.0, 200, 100);
    let mid = a.render(0.5, 200, 100);
    assert_eq!(start.get_pixel(20, 50).0, [255, 0, 0, 255]);
    assert_eq!(start.get_pixel(100, 50).0[3], 0, "transparent elsewhere");
    assert_eq!(mid.get_pixel(100, 50).0, [255, 0, 0, 255], "moved to the middle at 0.5 s");
}

/// Dragging the files panel edge far right, or the timeline edge far up, must not hide the player.
#[test]
fn panels_cannot_swallow_the_player() {
    let _turn = settings_lock();
    check_panels(1440.0, 854.0, 0);
    check_panels(2560.0, 1440.0, 9);
}

fn check_panels(sw: f32, sh: f32, extra_files: usize) {
    use eframe::egui;
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: true, level: Some(crate::features::Level::Beginner), open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    let mut t = 0.0;
    let mut step = |app: &mut crate::app::App, events: Vec<egui::Event>| {
        t += 0.016;
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(sw, sh)));
        input.time = Some(t);
        input.focused = true;
        input.events = events;
        app.test_rects.clear();
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    let player = |app: &crate::app::App| app.test_rects.iter().find(|(n, _)| n == "player").map(|r| r.1).expect("player drawn");
    for n in 0..extra_files {
        let m = color_media(&mut app.p, [(n * 20) as u8, 90, 160]);
        if let Some(x) = app.p.media.iter_mut().find(|x| x.id == m) {
            x.name = format!("Fichier numéro {n} avec un nom assez long.mp4");
        }
    }
    for _ in 0..5 {
        step(&mut app, vec![]);
    }
    let before = player(&app);
    let btn = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let mut drag = |app: &mut crate::app::App, from: egui::Pos2, to: egui::Pos2| {
        step(app, vec![egui::Event::PointerMoved(from)]);
        step(app, vec![btn(from, true)]);
        for i in 1..=10 {
            step(app, vec![egui::Event::PointerMoved(from + (to - from) * (i as f32 / 10.0))]);
        }
        step(app, vec![btn(to, false)]);
        for _ in 0..3 {
            step(app, vec![]);
        }
    };
    // Edge between the files panel and the player.
    let edge = egui::pos2(before.left() - 10.0, before.center().y); // the player sits inside a 10 px margin
    drag(&mut app, edge, egui::pos2(sw - 5.0, edge.y));
    let after = player(&app);
    assert!(after.left() > before.left() + 50.0, "the files panel did widen ({} -> {})", before.left(), after.left());
    assert!(after.width() >= 400.0, "player keeps its room: {}", after.width());
    let cards: Vec<egui::Rect> = app.test_rects.iter().filter(|(n, _)| n.starts_with("card")).map(|r| r.1).collect();
    assert!(!cards.is_empty());
    for c in &cards {
        assert!(c.right() <= after.left() - 10.0, "a file card ({}) goes past the files panel (player at {})", c.right(), after.left());
    }
    let cols = cards.iter().filter(|c| (c.top() - cards[0].top()).abs() < 1.0).count();
    assert!(cols >= 2, "several columns when wide: {cols}");
    // And it shrinks back.
    let wide = after;
    let edge = egui::pos2(wide.left() - 10.0, wide.center().y);
    drag(&mut app, edge, egui::pos2(250.0, edge.y));
    let narrow = player(&app);
    assert!(narrow.left() < 300.0, "the files panel shrinks back: player now at {}", narrow.left());
    let after = narrow;
    // Edge between the player and the timeline.
    let edge = egui::pos2(after.center().x, after.bottom() + 10.0);
    drag(&mut app, edge, egui::pos2(edge.x, 5.0));
    let after = player(&app);
    assert!(after.height() >= 270.0, "player keeps its height: {}", after.height());
}

#[test]
#[ignore]
fn glyph_coverage() {
    let _turn = settings_lock();
    use eframe::egui;
    let ctx = egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: None, open: None };
    let _app = crate::app::App::with_context(&ctx, opts);
    let mut input = egui::RawInput::default();
    input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0)));
    let mut out = ctx.run_ui(input, |_| {});
    out.textures_delta.clear();
    let cands = ["➡", "╱", "▭", "⬜", "◯", "⭕", "●", "○", "◻", "⬛", "🔲", "📏", "↗", "⤴", "⬅", "⬆", "⬇", "🖼", "🔤", "✏", "🖌", "◼", "▢", "□", "■", "◢", "⟋", "/", "⇗", "🏹", "💾", "🎯", "🧲", "⏺", "🟥", "⚪", "🔴", "🔵"];
    ctx.fonts_mut(|f| {
        for c in cands {
            println!("GLYPH {c} {}", f.has_glyphs(&egui::FontId::proportional(14.0), c));
        }
    });
    let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
    out.textures_delta.clear();
}

#[test]
fn thumbnail_draws_shapes_text_and_background() {
    use crate::thumb::*;
    let mut doc = ThumbDoc { background: ThumbBg::Color([0, 0, 255, 255]), ..Default::default() };
    let r = doc.add(ThumbKind::Rect);
    if let Some(it) = doc.item_mut(r) {
        it.a = [0.0, 0.0];
        it.b = [0.25, 0.5];
        it.fill = Some([255, 0, 0, 255]);
        it.width = 0.0;
    }
    let t = doc.add(ThumbKind::Text);
    if let Some(it) = doc.item_mut(t) {
        it.a = [0.5, 0.5];
        it.text = "MMM".into();
        it.size = 0.3;
        it.outline = None;
    }
    let a = doc.add(ThumbKind::Arrow);
    if let Some(it) = doc.item_mut(a) {
        it.a = [0.1, 0.9];
        it.b = [0.4, 0.9];
        it.color = [0, 255, 0, 255];
    }
    let text = crate::render::TextRenderer::new();
    let mut cache = ImageCache::default();
    let img = render(&doc, 320, 180, None, &mut cache, &text);
    assert_eq!(img.get_pixel(20, 40).0, [255, 0, 0, 255], "filled rectangle");
    assert_eq!(img.get_pixel(300, 20).0, [0, 0, 255, 255], "background colour");
    let white = (160..300).flat_map(|x| (95..170).map(move |y| (x, y))).filter(|&(x, y)| img.get_pixel(x, y).0 == [255, 255, 255, 255]).count();
    assert!(white > 200, "text drawn ({white} white pixels)");
    assert_eq!(img.get_pixel(110, 162).0[1], 255, "arrow drawn");
    // Text box measured for selection.
    let (lo, hi) = doc.items[1].bounds(&text);
    assert!(hi[0] > lo[0] + 0.1 && hi[1] > lo[1] + 0.2);
}

/// In the editor, a rectangle dragged close to the left edge snaps exactly onto it.
#[test]
fn thumbnail_editor_snaps_to_edges() {
    let _turn = settings_lock();
    use eframe::egui;
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: true, level: Some(crate::features::Level::Expert), open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.open_thumbnail();
    let id = app.p.thumbnail.as_mut().unwrap().add(crate::thumb::ThumbKind::Rect);
    let mut t = 0.0;
    let mut step = |app: &mut crate::app::App, events: Vec<egui::Event>| {
        t += 0.016;
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0)));
        input.time = Some(t);
        input.focused = true;
        input.events = events;
        app.test_rects.clear();
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    for _ in 0..4 {
        step(&mut app, vec![]);
    }
    let canvas = app.test_rects.iter().find(|(n, _)| n == "thumb_canvas").map(|r| r.1).expect("editor shown");
    for _ in 0..30 {
        step(&mut app, vec![]);
    }
    let later = app.test_rects.iter().find(|(n, _)| n == "thumb_canvas").map(|r| r.1).unwrap();
    assert_eq!(canvas, later, "the editor window keeps its size");
    let it = app.p.thumbnail.as_ref().unwrap().items.iter().find(|i| i.id == id).unwrap().clone();
    // Grab the rectangle's middle and move it so its left edge lands 5 px from the thumbnail's edge.
    let mid = egui::pos2(canvas.left() + (it.a[0] + it.b[0]) * 0.5 * canvas.width(), canvas.top() + (it.a[1] + it.b[1]) * 0.5 * canvas.height());
    let target = mid - egui::vec2(it.a[0] * canvas.width() - 5.0, 0.0);
    let btn = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    step(&mut app, vec![egui::Event::PointerMoved(mid)]);
    step(&mut app, vec![btn(mid, true)]);
    for i in 1..=10 {
        step(&mut app, vec![egui::Event::PointerMoved(mid + (target - mid) * (i as f32 / 10.0))]);
    }
    step(&mut app, vec![btn(target, false)]);
    step(&mut app, vec![]);
    let moved = app.p.thumbnail.as_ref().unwrap().items.iter().find(|i| i.id == id).unwrap().clone();
    let canvas2 = app.test_rects.iter().find(|(n, _)| n == "thumb_canvas").map(|r| r.1);
    assert_eq!(canvas2, Some(canvas));
    assert_eq!(app.thumb_sel, Some(id));
    assert!(moved.a[0].abs() < 1e-6, "left edge snapped onto the thumbnail edge: {}", moved.a[0]);
    assert!(((moved.b[0] - moved.a[0]) - (it.b[0] - it.a[0])).abs() < 1e-5, "size kept");
    // Saving writes a 16:9 picture (PNG, or JPG at 1920×1080).
    let dir = std::env::temp_dir();
    let png = dir.join(format!("bobine-vignette-{}.png", std::process::id()));
    let jpg = dir.join(format!("bobine-vignette-{}.jpg", std::process::id()));
    app.thumb_save_to(Some(png.clone()));
    app.thumb_out_h = 1080;
    app.thumb_save_to(Some(jpg.clone()));
    let (pw, ph) = image::image_dimensions(&png).expect("png written");
    let (jw, jh) = image::image_dimensions(&jpg).expect("jpg written");
    std::fs::remove_file(&png).ok();
    std::fs::remove_file(&jpg).ok();
    assert_eq!((pw, ph, jw, jh), (1280, 720, 1920, 1080));
    // Undo brings it back.
    app.do_undo();
    let back = app.p.thumbnail.as_ref().unwrap().items.iter().find(|i| i.id == id).map(|i| i.a[0]);
    assert!(back.map(|x| (x - it.a[0]).abs() < 1e-6).unwrap_or(true));
}

#[test]
fn new_circle_is_round_on_16_9() {
    let it = crate::thumb::ThumbItem::new(1, crate::thumb::ThumbKind::Ellipse);
    let (w, h) = ((it.b[0] - it.a[0]) * 1280.0, (it.b[1] - it.a[1]) * 720.0);
    assert!((w - h).abs() < 0.5, "{w} × {h} pixels");
}

/// Each font writes differently, and emojis are drawn in colour in titles and thumbnails.
#[test]
fn fonts_and_emojis_draw() {
    use crate::model::{FontChoice, TextStyle};
    let text = TextRenderer::new();
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for f in FontChoice::ALL {
        let st = TextStyle { text: "Bonjour".into(), font: f, shadow: false, ..Default::default() };
        let img = render::render_title(&st, 320, 180, &text);
        let ink = img.pixels().filter(|p| p[3] > 128).count();
        assert!(ink > 150, "{} draws letters ({ink})", f.label());
        assert!(!seen.contains(img.as_raw()), "{} looks different from the others", f.label());
        seen.push(img.as_raw().clone());
    }
    // A title with an emoji: the yellow face appears, and it takes room in the line.
    let st = TextStyle { text: "Salut 😀".into(), shadow: false, ..Default::default() };
    let img = render::render_title(&st, 320, 180, &text);
    let yellow = img.pixels().filter(|p| p[3] > 200 && p[0] > 230 && p[1] > 180 && p[2] < 110).count();
    assert!(yellow > 100, "emoji drawn in colour ({yellow})");
    assert!(text.measure("A😀", 40.0).0 > text.measure("A", 40.0).0 + 30.0);
    // A thumbnail emoji stays square and fills its box.
    use crate::thumb::*;
    let mut doc = ThumbDoc { background: ThumbBg::Color([0, 0, 0, 255]), ..Default::default() };
    let id = doc.add(ThumbKind::Emoji);
    doc.item_mut(id).unwrap().text = "😀".into();
    let img = render(&doc, 640, 360, None, &mut ImageCache::default(), &text);
    let (lo, hi) = doc.items[0].bounds(&text);
    assert!((((hi[0] - lo[0]) * 640.0) - ((hi[1] - lo[1]) * 360.0)).abs() < 1.0, "square box");
    let c = img.get_pixel((((lo[0] + hi[0]) * 0.5) * 640.0) as u32, (((lo[1] + hi[1]) * 0.5) * 360.0 - 25.0) as u32).0;
    assert!(c[0] > 200 && c[1] > 150 && c[2] < 120, "yellow face in the middle, got {c:?}");
    // Old projects without a font still open.
    let old: TextStyle = serde_json::from_str(r#"{"text":"x","size":0.1,"color":[1,2,3,255],"background":false,"bg_color":[0,0,0,0],"shadow":true,"pos":"Center"}"#).unwrap();
    assert_eq!(old.font, FontChoice::Classique);
}

/// Importing a zip takes the photos out next to it (and nothing else, never outside), then imports them.
#[test]
fn zip_import_takes_photos_out() {
    let _turn = settings_lock();
    use std::io::Write;
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let dir = std::env::temp_dir().join(format!("bobine-zip-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(8, 6, image::Rgba([0, 200, 0, 255])))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let zpath = dir.join("Mes photos.zip");
    {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&zpath).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        for name in ["Takeout/Album/b.png", "Takeout/Album/a.png", "Takeout/Album/a.png.json", "__MACOSX/._a.png", "../dehors.png"] {
            z.start_file(name, o).unwrap();
            z.write_all(if name.ends_with(".json") { b"{}" } else { &png }).unwrap();
        }
        z.finish().unwrap();
    }
    let u = crate::unzip::extract(&zpath).unwrap();
    assert_eq!(u.folder, dir.join("Mes photos"));
    let names: Vec<String> = u.files.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["a.png", "b.png"]);
    assert!(u.skipped >= 1, "the .json note is left out");
    assert!(!dir.join("dehors.png").exists(), "nothing written outside the folder");
    // Through the import button / drag and drop.
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: None, open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.import_paths(vec![zpath.clone()]);
    let start = std::time::Instant::now();
    let mut t = 0.0;
    while app.p.media.len() < 2 && start.elapsed().as_secs() < 10 {
        t += 0.016;
        frame_at(&mut app, &ctx, 1440.0, 880.0, t);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(app.p.media.len(), 2);
    assert!(app.p.media.iter().all(|m| m.kind == MediaKind::Image));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A computer in light mode (common on Windows) must not turn bold texts black on the dark window.
#[test]
fn light_system_theme_keeps_texts_light() {
    let _turn = settings_lock();
    use eframe::egui;
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: None, open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    let mut strong = egui::Color32::BLACK;
    let mut panel = egui::Color32::WHITE;
    for k in 0..3 {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 880.0)));
        input.time = Some(k as f64 * 0.016);
        input.system_theme = Some(egui::Theme::Light);
        let mut out = ctx.run_ui(input, |ui| {
            app.draw(ui);
            strong = ui.visuals().strong_text_color();
            panel = ui.visuals().panel_fill;
        });
        out.textures_delta.clear();
    }
    assert!(strong.r() > 200 && strong.g() > 200, "bold text is light, got {strong:?}");
    assert!(panel.r() < 60, "window stays dark, got {panel:?}");
}

/// Writes the icon files used by the installers (run by hand after changing the drawing:
/// `cargo test make_icon_files -- --ignored`).
#[test]
#[ignore]
fn make_icon_files() {
    use image::codecs::ico::{IcoEncoder, IcoFrame};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icon");
    std::fs::create_dir_all(&dir).unwrap();
    for s in [48, 128, 256, 512] {
        crate::icon::draw(s).save(dir.join(format!("bobine-{s}.png"))).unwrap();
    }
    let frames: Vec<IcoFrame> = [16u32, 24, 32, 48, 64, 128, 256]
        .iter()
        .map(|&s| {
            let mut png = Vec::new();
            image::DynamicImage::ImageRgba8(crate::icon::draw(s)).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
            IcoFrame::with_encoded(png, s, s, image::ExtendedColorType::Rgba8).unwrap()
        })
        .collect();
    IcoEncoder::new(std::fs::File::create(dir.join("bobine.ico")).unwrap()).encode_images(&frames).unwrap();
}

#[test]
fn icon_draws() {
    let img = crate::icon::draw(64);
    assert_eq!(img.get_pixel(0, 0)[3], 0, "transparent corner");
    let c = img.get_pixel(20, 12);
    assert!(c[0] > 200 && c[1] > 100 && c[2] < 120, "orange reel, got {c:?}");
}

#[test]
fn update_versions_and_program_swap() {
    use crate::updater::*;
    assert!(newer("0.4.0", "0.3.0"));
    assert!(newer("v0.10.0", "0.9.9"));
    assert!(newer("1.0", "0.99.1"));
    assert!(!newer("0.3.0", "0.3.0"));
    assert!(!newer("0.2.9", "0.3.0"));
    // The program file is replaced while the old one is kept aside.
    let dir = std::env::temp_dir().join(format!("bobine-swap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("new")).unwrap();
    let exe = dir.join("bobine");
    std::fs::write(&exe, b"old").unwrap();
    std::fs::write(dir.join("new/bobine"), b"new").unwrap();
    swap_program(&exe, &dir.join("new/bobine")).unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), b"new");
    assert!(dir.join(if cfg!(windows) { "bobine.ancien.exe" } else { "bobine.ancien" }).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Downloads the latest published version as if this were an older one (needs internet).
#[test]
#[ignore]
fn update_downloads_latest_release() {
    use crate::updater::*;
    std::env::set_var("BOBINE_DATA_DIR", std::env::temp_dir().join(format!("bobine-upd-{}", std::process::id())));
    for kind in [InstallKind::LinuxFolder, InstallKind::LinuxPackage] {
        let st = std::sync::Mutex::new(UpdState::Checking);
        run(kind, "0.0.1", &st, &|| {}).unwrap();
        let s = st.lock().unwrap().clone();
        eprintln!("{kind:?}: {s:?}");
        match s {
            UpdState::Ready { staged, .. } => {
                assert!(std::fs::metadata(&staged).unwrap().len() > 1_000_000);
                if kind == InstallKind::LinuxFolder {
                    let out = std::process::Command::new(&staged).arg("--screenshot").arg(staged.with_file_name("s.png")).env("BOBINE_NO_UPDATE", "1").env("BOBINE_NO_AUTO_FFMPEG", "1").status().unwrap();
                    assert!(out.success(), "downloaded program starts");
                }
            }
            other => panic!("not ready: {other:?}"),
        }
    }
    let st = std::sync::Mutex::new(UpdState::Checking);
    run(InstallKind::LinuxFolder, "99.0.0", &st, &|| {}).unwrap();
    assert_eq!(*st.lock().unwrap(), UpdState::UpToDate);
}

/// A .webm film (VP9 picture, Opus sound) is seen with its sound, and the sound is read (needs FFmpeg).
#[test]
#[ignore]
fn webm_sound_is_read() {
    let tools = crate::media::tools().expect("ffmpeg");
    let dir = std::env::temp_dir().join(format!("bobine-webm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("film.webm");
    assert!(std::process::Command::new(&tools.ffmpeg)
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=25", "-f", "lavfi", "-i", "sine=frequency=440", "-t", "2", "-c:v", "libvpx-vp9", "-c:a", "libopus"])
        .arg(&f)
        .status()
        .unwrap()
        .success());
    let m = crate::media::probe(&f).unwrap();
    assert_eq!(m.kind, MediaKind::Video);
    assert!(m.has_audio && m.duration_known, "sound seen");
    let peaks = crate::media::waveform(&f.to_string_lossy()).expect("sound decoded");
    assert!(peaks.iter().any(|&p| p > 20), "sound is not silent");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A new title starts with the settings of the last title changed (no fades if they were removed).
#[test]
fn new_title_reuses_last_title_settings() {
    let _turn = settings_lock();
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: None, open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.s.title_defaults = None;
    app.add_title();
    let first = app.sel.unwrap();
    frame_at(&mut app, &ctx, 1440.0, 880.0, 0.1);
    // Choosing an existing title changes nothing; changing it does.
    let mut c = app.p.clip(first).unwrap().clone();
    c.fade_in = 0.0;
    c.fade_out = 0.0;
    let ts = c.text.as_mut().unwrap();
    ts.font = crate::model::FontChoice::Bd;
    ts.color = [255, 220, 0, 255];
    ts.pos = TextPos::Bottom;
    ts.text = "Premier".into();
    app.commit_clip(c, "Régler le clip");
    frame_at(&mut app, &ctx, 1440.0, 880.0, 0.2);
    app.t = 10.0;
    app.add_title();
    let second = app.p.clip(app.sel.unwrap()).unwrap().clone();
    assert_ne!(second.id, first);
    assert_eq!((second.fade_in, second.fade_out), (0.0, 0.0), "no fades, like the last title");
    let ts = second.text.unwrap();
    assert_eq!(ts.font, crate::model::FontChoice::Bd);
    assert_eq!(ts.color, [255, 220, 0, 255]);
    assert_eq!(ts.pos, TextPos::Bottom);
    assert!(ts.text.is_empty(), "the text starts empty");
    // Remembered for next time too.
    let saved = crate::features::Settings::load();
    assert!(saved.title_defaults.is_some_and(|d| d.fade_in == 0.0));
    app.s.title_defaults = None;
    app.s.save();
}

/// The background preview: newest request wins, pictures arrive without the window waiting.
#[test]
fn preview_worker_makes_pictures_in_background() {
    use crate::preview::*;
    use std::sync::Arc;
    let mut p = Project::new(Format::Landscape);
    let m = p.add_media(Media { id: 0, name: "mire".into(), path: None, kind: MediaKind::TestPattern, duration: 3600.0, duration_known: true, width: 0, height: 0, has_audio: false, color: [0, 0, 0, 255] });
    let c = p.make_clip(m, crate::model::MAIN_TRACK, 0.0).unwrap();
    p.insert_clip(c);
    let p = Arc::new(p);
    let w = Worker::start(TextRenderer::new(), None);
    let start = std::time::Instant::now();
    for n in 0..20 {
        w.request(Request { project: p.clone(), key: (1, n, false, None, 320, 180), t: n as f64 / 25.0, playing: true, generation: 0 });
    }
    assert!(start.elapsed().as_millis() < 50, "asking never waits");
    let mut got = None;
    while start.elapsed().as_secs() < 5 {
        if let Some(d) = w.latest() {
            got = Some(d);
            if got.as_ref().unwrap().key.1 == 19 {
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let d = got.expect("a picture arrived");
    assert_eq!(d.key.1, 19, "the newest request is the one made");
    assert_eq!((d.img.width(), d.img.height()), (320, 180));
    assert!(d.img.get_pixel(10, 10)[3] == 255, "picture drawn");
}

/// Reading a real HD film for the preview: playback speed and jump time (needs FFmpeg).
#[test]
#[ignore]
fn preview_reads_hd_film_fast_enough() {
    use crate::render::FrameSource;
    let tools = crate::media::tools().expect("ffmpeg");
    let dir = std::env::temp_dir().join(format!("bobine-scrub-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("film.mp4");
    assert!(std::process::Command::new(&tools.ffmpeg)
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=1920x1080:rate=30", "-t", "20", "-c:v", "libx264", "-g", "120", "-pix_fmt", "yuv420p"])
        .arg(&f)
        .status()
        .unwrap()
        .success());
    let m = crate::media::probe(&f).unwrap();
    let mut p = Project::new(Format::Landscape);
    let id = p.add_media(m);
    let c = p.make_clip(id, crate::model::MAIN_TRACK, 0.0).unwrap();
    let media = p.media(id).unwrap().clone();
    let mut store = crate::media::MediaStore::new(TextRenderer::new());
    store.fps = 25.0;
    let start = std::time::Instant::now();
    for k in 0..12 {
        assert!(store.frame(&media, &c, (k * 7 % 19) as f64 + 0.5, 960, 540).is_some());
    }
    let jump = start.elapsed().as_secs_f64() / 12.0;
    let start = std::time::Instant::now();
    for n in 0..125 {
        assert!(store.frame(&media, &c, 2.0 + n as f64 / 25.0, 960, 540).is_some());
    }
    let play = start.elapsed().as_secs_f64();
    eprintln!("jump {jump:.3}s, 5 s of playback read in {play:.2}s");
    assert!(play < 5.0, "faster than real time");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The window with the background preview: the picture arrives and follows playback.
#[test]
fn window_preview_in_background_follows_playback() {
    let _turn = settings_lock();
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: true, level: None, open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.pv = Some(crate::preview::Worker::start(TextRenderer::new(), None));
    let mut t = 0.0;
    let wait_picture = |app: &mut crate::app::App, t: &mut f64| {
        let start = std::time::Instant::now();
        let before = app.last_frame.clone();
        while start.elapsed().as_secs() < 5 {
            *t += 0.016;
            frame_at(app, &ctx, 1440.0, 880.0, *t);
            if app.last_frame.is_some() && app.last_frame.as_ref().map(|a| std::sync::Arc::as_ptr(a)) != before.as_ref().map(|b| std::sync::Arc::as_ptr(b)) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        false
    };
    assert!(wait_picture(&mut app, &mut t), "first picture arrives");
    // The first one is made before the player's size on screen is known.
    app.t = 5.0;
    assert!(wait_picture(&mut app, &mut t));
    let w0 = app.last_frame.as_ref().unwrap().width();
    let fit = (app.player_px.round() as u32).min(1920).max(640);
    assert_eq!(w0, fit, "as sharp as the player on screen");
    app.t = 6.0;
    let ok = wait_picture(&mut app, &mut t);
    assert!(ok, "a new picture after moving the red line");
    assert_eq!(app.last_frame.as_ref().unwrap().width(), w0);
    app.playing = true;
    // A picture asked for before may still arrive first: wait for the ones made while playing.
    let mut lighter = false;
    for _ in 0..5 {
        assert!(wait_picture(&mut app, &mut t), "picture while playing");
        if app.last_frame.as_ref().unwrap().width() < w0 {
            lighter = true;
            break;
        }
    }
    assert!(lighter, "lighter picture while playing");
    app.playing = false;
}

/// Voice pitch: an octave up doubles the frequency without changing the length; "only the voice"
/// leaves the sides of the stereo sound untouched (needs FFmpeg).
#[test]
#[ignore]
fn voice_pitch_changes_without_speed() {
    let tools = crate::media::tools().expect("ffmpeg");
    let dir = std::env::temp_dir().join(format!("bobine-pitch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("voix.wav");
    // Centre: 440 Hz ("voice"); sides: 300 Hz in opposite phase (no centre part).
    assert!(std::process::Command::new(&tools.ffmpeg)
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", "aevalsrc=0.3*sin(2*PI*440*t)+0.2*sin(2*PI*300*t)|0.3*sin(2*PI*440*t)-0.2*sin(2*PI*300*t):s=48000:d=2"])
        .arg(&src)
        .status()
        .unwrap()
        .success());
    let mut p = Project::new(Format::Landscape);
    let m = crate::media::probe(&src).unwrap();
    let id = p.add_media(m);
    let c = p.make_clip(id, crate::model::MAIN_TRACK, 0.0).unwrap();
    let cid = p.insert_clip(c);
    // Frequency of a signal from its zero crossings.
    let freq = |s: &[f32]| {
        let body = &s[4800..s.len() - 4800];
        let z = body.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
        z as f64 / 2.0 / (body.len() as f64 / 48000.0)
    };
    let render = |p: &Project| -> (Vec<f32>, Vec<f32>) {
        let g = crate::mix::graph(&crate::mix::parts(p, 0.0, 2.0), 0);
        let mut cmd = std::process::Command::new(&tools.ffmpeg);
        cmd.args(["-v", "error"]);
        let out = cmd.args(&g.args).args(["-f", "f32le", "-ac", "2", "-ar", "48000", "-"]).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let v: Vec<f32> = out.stdout.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let mid: Vec<f32> = v.chunks_exact(2).map(|s| s[0] + s[1]).collect();
        let side: Vec<f32> = v.chunks_exact(2).map(|s| s[0] - s[1]).collect();
        (mid, side)
    };
    let (mid, side) = render(&p);
    eprintln!("normal: centre {:.0} Hz, sides {:.0} Hz, {} samples", freq(&mid), freq(&side), mid.len());
    p.clip_mut(cid).unwrap().pitch = 12.0;
    let (mid, side) = render(&p);
    eprintln!("+12 all: centre {:.0} Hz, sides {:.0} Hz, {} samples", freq(&mid), freq(&side), mid.len());
    assert!((freq(&mid) - 880.0).abs() < 25.0, "centre an octave up");
    assert!((freq(&side) - 600.0).abs() < 25.0, "sides an octave up too");
    assert!((mid.len() as f64 / 48000.0 - 2.0).abs() < 0.1, "same length");
    p.clip_mut(cid).unwrap().pitch_voice_only = true;
    let (mid, side) = render(&p);
    eprintln!("+12 voice only: centre {:.0} Hz, sides {:.0} Hz, {} samples", freq(&mid), freq(&side), mid.len());
    assert!((freq(&mid) - 880.0).abs() < 40.0, "voice an octave up");
    assert!((freq(&side) - 300.0).abs() < 10.0, "the rest unchanged");
    assert!((mid.len() as f64 / 48000.0 - 2.0).abs() < 0.1, "same length");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Recent projects appear as cards at the top of the welcome screen; a click opens the project.
#[test]
fn welcome_recent_project_cards_open_projects() {
    let _turn = settings_lock();
    use eframe::egui;
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let dir = std::env::temp_dir().join("bobine-recent-test");
    std::fs::create_dir_all(&dir).unwrap();
    let mut paths = Vec::new();
    for name in ["Vacances à la mer", "Anniversaire de Léa", "Fourmis"] {
        let mut p = Project::new(Format::Landscape);
        p.name = name.into();
        let m = p.add_media(Media { id: 0, name: "fond".into(), path: None, kind: MediaKind::Color, duration: 3600.0, duration_known: true, width: 0, height: 0, has_audio: false, color: [200, 30, 30, 255] });
        let c = p.make_clip(m, crate::model::MAIN_TRACK, 0.0).unwrap();
        p.insert_clip(c);
        let f = dir.join(format!("{name}.bobine"));
        std::fs::write(&f, serde_json::to_string(&p).unwrap()).unwrap();
        paths.push(f.to_string_lossy().into_owned());
    }
    let ctx = egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: None, open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.recovery = None; // a real recovery copy on this computer would ask its question first
    app.s.recent = paths.clone();
    app.s.recent.push("/nulle/part/disparu.bobine".into());
    let mut t = 0.0;
    let mut step = |app: &mut crate::app::App, events: Vec<egui::Event>| {
        t += 0.016;
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 854.0)));
        input.time = Some(t);
        input.focused = true;
        input.events = events;
        app.test_rects.clear();
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    for _ in 0..4 {
        step(&mut app, vec![]);
    }
    let cards: Vec<_> = app.test_rects.iter().filter(|(n, _)| n.starts_with("recent")).cloned().collect();
    assert_eq!(cards.len(), 3, "one card per existing project (the missing one is left out)");
    let (_, r) = cards.iter().find(|(n, _)| n == "recent1").unwrap().clone();
    assert!(r.top() < 400.0, "cards near the top of the welcome screen, got {r:?}");
    let c = r.center();
    let btn = |pressed| egui::Event::PointerButton { pos: c, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    step(&mut app, vec![egui::Event::PointerMoved(c)]);
    step(&mut app, vec![btn(true)]);
    step(&mut app, vec![btn(false)]);
    step(&mut app, vec![]);
    assert_eq!(app.path.as_ref().map(|p| p.to_string_lossy().into_owned()), Some(paths[1].clone()), "the clicked project is open");
    assert_eq!(app.p.name, "Anniversaire de Léa");
    assert_eq!(app.s.recent[0], paths[1], "now first in the list");
    app.s.recent.clear();
    app.s.save();
}

/// "Séparer le son": the film's sound moves to a sound track at the same place, heard once.
#[test]
fn separate_sound_puts_it_on_a_sound_track() {
    let _turn = settings_lock();
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: None, open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    let film = Media { id: 0, name: "plage.mp4".into(), path: Some("/tmp/plage.mp4".into()), kind: MediaKind::Video, duration: 10.0, duration_known: true, width: 1920, height: 1080, has_audio: true, color: [0; 4] };
    let m = app.p.add_media(film);
    let first = app.add_to_timeline(m, None).unwrap();
    let v = app.add_to_timeline(m, None).unwrap();
    if let Some(c) = app.p.clip_mut(v) {
        c.src_in = 2.0;
        c.src_out = 7.0;
        c.volume = 0.8;
    }
    app.p.pack();
    let before = app.p.clip(v).unwrap().clone();
    let clips_before = app.p.clips.len();
    app.separate_sound(&[v]);
    assert_eq!(app.p.clips.len(), clips_before + 1);
    let s = app.p.clip(app.sel.unwrap()).unwrap().clone();
    let sm = app.p.media(s.media).unwrap().clone();
    assert_eq!(sm.kind, MediaKind::Audio);
    assert_eq!(sm.path, Some("/tmp/plage.mp4".into()), "same file");
    assert_eq!(app.p.tracks[s.track].kind, TrackKind::Audio);
    assert_eq!((s.start, s.src_in, s.src_out, s.volume), (before.start, 2.0, 7.0, 0.8), "same place, same part, same settings");
    assert!(app.p.clip(v).unwrap().muted, "the video's own sound is off");
    // Heard once: the mix has the sound clip only.
    let inputs = crate::mix::parts(&app.p, 0.0, 20.0);
    assert_eq!(inputs.len(), 2, "first film clip + the separated sound (not the muted video)");
    // A second separation reuses the same sound entry.
    app.separate_sound(&[first]);
    assert_eq!(app.p.media.iter().filter(|x| x.kind == MediaKind::Audio).count(), 1);
    assert!(app.sound_separable(&[v, first]).is_empty(), "nothing left to separate");
    // Undo puts things back (both separations, made within a second, are one step).
    app.do_undo();
    assert_eq!(app.p.clips.len(), clips_before);
    assert!(!app.p.clip(v).unwrap().muted);
}

/// Progressive zoom: smooth from start to end, towards the chosen point, then stays zoomed;
/// cutting the clip keeps it in place; the point is chosen with a click in the player.
#[test]
fn progressive_zoom_moves_towards_the_point() {
    let _turn = settings_lock();
    use crate::model::{zoom_at, ZoomMove};
    use eframe::egui;
    let z = ZoomMove { start: 2.0, end: 4.0, amount: 2.0, target: [0.25, 0.25], back: None };
    let one = |z: &ZoomMove, t| zoom_at(std::slice::from_ref(z), t);
    assert_eq!(one(&z, 1.0), (1.0, 0.5, 0.5), "not zoomed before");
    let (zm, cx, cy) = one(&z, 3.0);
    assert!(zm > 1.2 && zm < 1.8 && cx < 0.5 && cy < 0.5, "half way");
    assert_eq!(one(&z, 9.0), (2.0, 0.25, 0.25), "stays zoomed on the point");
    assert_eq!(one(&ZoomMove { target: [0.0, 1.0], ..z.clone() }, 9.0), (2.0, 0.25, 0.75), "never shows outside the picture");
    // Back to 1×, then a second zoom; a zoom without way back glides straight to the next point.
    let back = ZoomMove { back: Some([5.0, 6.0]), ..z.clone() };
    assert_eq!(one(&back, 4.5), (2.0, 0.25, 0.25));
    assert_eq!(one(&back, 6.5), (1.0, 0.5, 0.5), "back at 1×");
    let second = ZoomMove { start: 7.0, end: 8.0, amount: 3.0, target: [0.75, 0.75], back: None };
    assert_eq!(zoom_at(&[second.clone(), back.clone()], 9.0), (3.0, 0.75, 0.75), "second zoom, in any order");
    let (zm, cx, _) = zoom_at(&[z.clone(), second.clone()], 7.5);
    assert!(zm > 2.0 && zm < 3.0 && cx > 0.3 && cx < 0.7, "glides from one point to the other: {zm} {cx}");
    assert_eq!(zoom_at(&[z.clone(), second.clone()], 6.0), (2.0, 0.25, 0.25), "holds between the two");
    // Projects saved by 0.4.4 had a single zoom.
    let old: crate::model::Clip = {
        let mut v = serde_json::to_value(Project::new(Format::Landscape).make_clip(0, 0, 0.0).unwrap_or_else(|| {
            let mut p = Project::new(Format::Landscape);
            let m = color_media(&mut p, [1, 2, 3]);
            p.make_clip(m, 0, 0.0).unwrap()
        })).unwrap();
        v.as_object_mut().unwrap().remove("zooms");
        v["zoom"] = serde_json::json!({"start": 2.0, "end": 4.0, "amount": 2.0, "target": [0.25, 0.25]});
        serde_json::from_value(v).unwrap()
    };
    assert_eq!(old.zooms, vec![z.clone()]);

    // Picture: top-left quarter red, the rest blue.
    let mut p = Project::new(Format::Landscape);
    p.width = 320;
    p.height = 180;
    let m = p.add_media(Media { id: 0, name: "photo".into(), path: Some("/tmp/x.png".into()), kind: MediaKind::Image, duration: 3600.0, duration_known: true, width: 320, height: 180, has_audio: false, color: [0; 4] });
    let mut c = p.make_clip(m, crate::model::MAIN_TRACK, 0.0).unwrap();
    c.src_out = 6.0;
    c.zooms = vec![z.clone()];
    let cid = p.insert_clip(c);
    let mut store = crate::media::MediaStore::new(TextRenderer::new());
    store.images.insert(m, std::sync::Arc::new(image::RgbaImage::from_fn(320, 180, |x, y| if x < 160 && y < 90 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 0, 255, 255]) })));
    let text = TextRenderer::new();
    let red = |px: image::Rgba<u8>| px[0] > 200 && px[2] < 60;
    let before = render::render_frame(&p, 1.0, 320, 180, &mut store, &text);
    assert!(!red(*before.get_pixel(240, 135)) && red(*before.get_pixel(80, 45)));
    let after = render::render_frame(&p, 5.0, 320, 180, &mut store, &text);
    assert!(red(*after.get_pixel(240, 135)) && red(*after.get_pixel(20, 20)), "the red quarter fills the picture");
    // Cutting during the zoom changes nothing to what is seen.
    let mid = render::render_frame(&p, 3.0, 320, 180, &mut store, &text);
    p.split(cid, 2.5).unwrap();
    let mid2 = render::render_frame(&p, 3.0, 320, 180, &mut store, &text);
    assert_eq!(mid.as_raw(), mid2.as_raw(), "same picture after cutting the clip");

    // Choosing the point with a click in the player.
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: true, level: Some(crate::features::Level::Expert), open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    let vid = app.p.clips.iter().find(|c| c.track == crate::model::MAIN_TRACK).unwrap().id;
    app.p.clip_mut(vid).unwrap().zooms = vec![ZoomMove { start: 0.0, end: 1.0, amount: 2.0, target: [0.5, 0.5], back: None }];
    app.recovery = None;
    app.sel = Some(vid);
    app.zoom_pick = true;
    let mut t = 0.0;
    let mut step = |app: &mut crate::app::App, events: Vec<egui::Event>| {
        t += 0.016;
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 854.0)));
        input.time = Some(t);
        input.focused = true;
        input.events = events;
        app.test_rects.clear();
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    for _ in 0..4 {
        step(&mut app, vec![]);
    }
    let r = app.test_rects.iter().find(|(n, _)| n == "player_image").map(|x| x.1).expect("picture shown for choosing");
    let at = egui::pos2(r.left() + r.width() * 0.3, r.top() + r.height() * 0.2);
    let btn = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    step(&mut app, vec![egui::Event::PointerMoved(at)]);
    step(&mut app, vec![btn(true)]);
    step(&mut app, vec![btn(false)]);
    step(&mut app, vec![]);
    let tg = app.p.clip(vid).unwrap().zooms[0].target;
    assert!((tg[0] - 0.3).abs() < 0.02 && (tg[1] - 0.2).abs() < 0.02, "point chosen where clicked, got {tg:?}");
    assert!(!app.zoom_pick && !app.playing, "click used for the point, not for playing");
}

/// Swapping two clips at the start of the film: drag the second before the first (the others
/// make room as it moves), or use « Mettre avant le clip précédent ». A title on top follows its clip.
#[test]
fn clips_change_order_on_the_magnetic_track() {
    let _turn = settings_lock();
    use eframe::egui;
    let (mut p, ids) = three_clips();
    p.clip_mut(ids[1]).unwrap().src_out = 2.0; // second clip 2 s long
    p.pack();
    let tm = p.add_media(Media { id: 0, name: "Titre".into(), path: None, kind: MediaKind::Title, duration: 3600.0, duration_known: true, width: 0, height: 0, has_audio: false, color: [0; 4] });
    let mut title = p.make_clip(tm, 2, 4.5).unwrap();
    title.src_out = 1.0;
    let title = p.insert_clip(title);
    assert!(p.move_to_place(ids[1], 0));
    assert_eq!(p.main_order(), vec![ids[1], ids[0], ids[2]]);
    assert_eq!((p.clip(ids[1]).unwrap().start, p.clip(ids[0]).unwrap().start, p.clip(ids[2]).unwrap().start), (0.0, 2.0, 6.0));
    assert_eq!(p.clip(title).unwrap().start, 0.5, "the title moved with its clip");
    assert!(!p.move_to_place(ids[1], 0), "already first");

    // With the mouse.
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: Some(crate::features::Level::Beginner), open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.recovery = None;
    let (p, ids) = three_clips();
    app.p = p;
    app.rev += 1;
    let mut t = 0.0;
    let mut step = |app: &mut crate::app::App, events: Vec<egui::Event>| {
        t += 0.016;
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 854.0)));
        input.time = Some(t);
        input.focused = true;
        input.events = events;
        app.test_rects.clear();
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    for _ in 0..4 {
        step(&mut app, vec![]);
    }
    let row = app.test_rects.iter().find(|(n, _)| n == &format!("track{}", crate::model::MAIN_TRACK)).map(|x| x.1).expect("video track shown");
    let at = |sec: f64| egui::pos2(row.left() + row.width() * sec as f32, row.center().y);
    let btn = |p, pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    // Grab the second clip (4–8 s) in its middle and bring it to the very start.
    step(&mut app, vec![egui::Event::PointerMoved(at(6.0))]);
    step(&mut app, vec![btn(at(6.0), true)]);
    for k in 1..=12 {
        let s = 6.0 - k as f64 * 0.5;
        step(&mut app, vec![egui::Event::PointerMoved(at(s.max(0.2)))]);
    }
    step(&mut app, vec![btn(at(0.2), false)]);
    step(&mut app, vec![]);
    assert_eq!(app.p.main_order(), vec![ids[1], ids[0], ids[2]], "second clip now first");
    assert_eq!(app.p.clip(ids[0]).unwrap().start, 4.0);
    app.do_undo();
    assert_eq!(app.p.main_order(), ids, "one undo puts them back");
    // And with the menu.
    app.move_clip_place(ids[2], 1);
    assert_eq!(app.p.main_order(), vec![ids[0], ids[2], ids[1]]);
}

/// Windows has no HOME: the settings (recent projects, level, title defaults…) must still be kept.
#[test]
fn settings_are_kept_on_windows_too() {
    use crate::features::Settings;
    use std::path::PathBuf;
    let win = |k: &str| match k {
        "APPDATA" => Some(r"C:\Users\Léa\AppData\Roaming".into()),
        "USERPROFILE" => Some(r"C:\Users\Léa".into()),
        _ => None,
    };
    assert_eq!(Settings::path_for(true, win), Some(PathBuf::from(r"C:\Users\Léa\AppData\Roaming").join("Bobine").join("settings.json")));
    let linux = |k: &str| if k == "HOME" { Some("/home/lea".into()) } else { None };
    assert_eq!(Settings::path_for(false, linux), Some(PathBuf::from("/home/lea/.config/bobine/settings.json")));
}

/// Right click « Ajouter un zoom progressif ici »: the zoom starts where the click was, even at
/// the Débutant level (the tool is switched on), and the player waits for the point.
#[test]
fn zoom_added_from_the_timeline_menu() {
    let _turn = settings_lock();
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: Some(crate::features::Level::Beginner), open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.recovery = None;
    let (p, ids) = three_clips();
    app.p = p;
    assert!(!app.s.enabled(crate::features::Feature::ZoomIn));
    app.add_zoom_at(ids[1], 5.0); // second clip: 4–8 s
    let z = app.p.clip(ids[1]).unwrap().zooms[0].clone();
    assert_eq!((z.start, z.end), (1.0, 3.0), "starts 1 s into the clip, full zoom 2 s later");
    assert!(matches!(z.back, Some([b0, b1]) if b1 <= 4.0 && b0 > 3.0), "back at 1× before the clip ends: {:?}", z.back);
    assert!(app.s.enabled(crate::features::Feature::ZoomIn), "tool switched on");
    assert!(app.zoom_pick && app.sel == Some(ids[1]));
    // A second zoom on the same clip, then « Revenir à 1× » for the first one.
    app.add_zoom_at(ids[1], 7.5);
    assert_eq!(app.p.clip(ids[1]).unwrap().zooms.len(), 2);
    assert_eq!(app.p.clip(ids[1]).unwrap().zoom_index_at(7.8), Some(1));
    assert_eq!(app.p.clip(ids[1]).unwrap().zoom_index_at(4.5), Some(0));
    app.remove_zoom(ids[1], 1);
    app.zoom_back_at(ids[1], 0, 7.0);
    assert_eq!(app.p.clip(ids[1]).unwrap().zooms[0].back, Some([3.0, 4.0]));
    app.remove_zoom(ids[1], 0);
    assert!(app.p.clip(ids[1]).unwrap().zooms.is_empty());
    app.s.set_enabled(crate::features::Feature::ZoomIn, false);
    app.s.save();
}

/// « Tremblement »: the picture moves a little from one moment to the next, without showing
/// empty edges.
#[test]
fn shake_filter_moves_the_picture() {
    let mut p = Project::new(Format::Landscape);
    p.width = 160;
    p.height = 90;
    let m = p.add_media(Media { id: 0, name: "photo".into(), path: Some("/tmp/y.png".into()), kind: MediaKind::Image, duration: 3600.0, duration_known: true, width: 160, height: 90, has_audio: false, color: [0; 4] });
    let mut c = p.make_clip(m, MAIN_TRACK, 0.0).unwrap();
    c.src_out = 5.0;
    let mut f = Filter::new(FilterKind::Shake);
    f.value = 1.0;
    c.filters.push(f);
    p.insert_clip(c);
    let mut store = MediaStore::new(TextRenderer::new());
    store.images.insert(m, std::sync::Arc::new(image::RgbaImage::from_fn(160, 90, |x, y| image::Rgba([(x * 255 / 160) as u8, (y * 255 / 90) as u8, 128, 255]))));
    let text = TextRenderer::new();
    let a = render::render_frame(&p, 1.0, 160, 90, &mut store, &text);
    let b = render::render_frame(&p, 1.1, 160, 90, &mut store, &text);
    assert_ne!(a.as_raw(), b.as_raw(), "moves");
    for img in [&a, &b] {
        for (x, y) in [(0, 0), (159, 0), (0, 89), (159, 89)] {
            assert!(img.get_pixel(x, y)[2] > 100, "corner ({x},{y}) still filled");
        }
    }
}

/// « Couper les blancs »: quiet passages found from the sound, shown, then cut out — with the
/// separated sound of the same film cut the same way.
#[test]
fn silences_are_found_and_cut() {
    let _turn = settings_lock();
    use crate::silence::{quiet_parts, SilenceSettings};
    // 10 s of sound: speech, 2 s of silence at 3 s, speech, 0.4 s pause at 7 s, speech.
    let mut peaks = vec![150u8; 1000];
    for v in &mut peaks[300..500] {
        *v = 1;
    }
    for v in &mut peaks[700..740] {
        *v = 2;
    }
    let st = SilenceSettings::default();
    let parts = quiet_parts(&peaks, 0.0, 10.0, st);
    assert_eq!(parts.len(), 1, "the short pause is kept: {parts:?}");
    assert!((parts[0].0 - 3.15).abs() < 0.02 && (parts[0].1 - 4.85).abs() < 0.02, "with margins: {parts:?}");
    assert_eq!(quiet_parts(&peaks, 0.0, 10.0, SilenceSettings { min_len: 0.3, ..st }).len(), 2);
    assert!(quiet_parts(&peaks, 0.0, 10.0, SilenceSettings { threshold_db: -55.0, ..st }).is_empty(), "lower level: nothing quiet enough");

    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: Some(crate::features::Level::Beginner), open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.recovery = None;
    let mut p = Project::new(Format::Landscape);
    let film = p.add_media(Media { id: 0, name: "film".into(), path: Some("/tmp/film.mp4".into()), kind: MediaKind::Video, duration: 10.0, duration_known: true, width: 640, height: 360, has_audio: true, color: [0; 4] });
    let after = color_media(&mut p, [0, 0, 255]);
    let mut c = p.make_clip(film, MAIN_TRACK, 0.0).unwrap();
    c.muted = true;
    let cid = p.insert_clip(c);
    let end = p.track_end(MAIN_TRACK);
    let mut blue = p.make_clip(after, MAIN_TRACK, end).unwrap();
    blue.src_out = 2.0;
    let blue = p.insert_clip(blue);
    let sound = p.add_media(Media { id: 0, name: "film (son)".into(), path: Some("/tmp/film.mp4".into()), kind: MediaKind::Audio, duration: 10.0, duration_known: true, width: 0, height: 0, has_audio: true, color: [0; 4] });
    let son = p.tracks.iter().position(|t| t.kind == TrackKind::Audio).unwrap();
    let s = p.make_clip(sound, son, 0.0).unwrap();
    let sid = p.insert_clip(s);
    app.p = p;
    app.waves.insert(film, std::sync::Arc::new(peaks));
    app.analyse_silences(cid);
    assert!(app.s.enabled(crate::features::Feature::SilenceCut), "tool switched on");
    assert_eq!(app.silence_parts(cid).unwrap().len(), 1, "shown before cutting");
    app.cut_silences(cid);
    let main: Vec<_> = app.p.main_order();
    assert_eq!(main.len(), 3, "film in two pieces, then the blue clip");
    let total = 10.0 - 1.7;
    assert!((app.p.clip(blue).unwrap().start - total).abs() < 0.02, "the rest moved up: {}", app.p.clip(blue).unwrap().start);
    let sounds: Vec<_> = app.p.clips.iter().filter(|c| c.track == son).collect();
    assert_eq!(sounds.len(), 2, "its separated sound cut the same way");
    assert!(sounds.iter().any(|c| c.id == sid));
    for s in &sounds {
        assert!(app.p.clips.iter().any(|v| v.track == MAIN_TRACK && (v.start - s.start).abs() < 1e-6 && (v.src_in - s.src_in).abs() < 1e-6), "picture and sound still together");
    }
    app.do_undo();
    assert_eq!(app.p.main_order().len(), 2, "one undo puts it back");
    app.s.set_enabled(crate::features::Feature::SilenceCut, false);
    app.s.save();
}

/// « Sous-titres automatiques »: Whisper's answer becomes titles at the bottom, on a
/// « Sous-titres » track, at the right moments (a clip starting later in the film too).
#[test]
fn speech_becomes_subtitles() {
    let _turn = settings_lock();
    use crate::transcribe::{parse, wrap};
    let json = r#"{"transcription":[
        {"offsets":{"from":0,"to":2500},"text":" Bonjour à tous et bienvenue dans cette vidéo de vacances au bord de la mer."},
        {"offsets":{"from":2500,"to":2900},"text":" [BLANK_AUDIO]"},
        {"offsets":{"from":3000,"to":5000},"text":" (rires)"},
        {"offsets":{"from":5000,"to":7000},"text":" On commence ?"}]}"#;
    let segs = parse(json, 30);
    assert_eq!(segs.len(), 2, "silence and laughter left out");
    assert_eq!(segs[0].text, "Bonjour à tous et bienvenue\ndans cette vidéo de vacances\nau bord de la mer.");
    assert_eq!(wrap("un deux trois", 7), "un deux\ntrois");

    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: Some(crate::features::Level::Beginner), open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.recovery = None;
    let mut p = Project::new(Format::Landscape);
    let film = p.add_media(Media { id: 0, name: "film".into(), path: Some("/tmp/film.mp4".into()), kind: MediaKind::Video, duration: 30.0, duration_known: true, width: 640, height: 360, has_audio: true, color: [0; 4] });
    let first = color_media(&mut p, [0, 0, 255]);
    let mut b = p.make_clip(first, MAIN_TRACK, 0.0).unwrap();
    b.src_out = 4.0;
    p.insert_clip(b);
    let mut c = p.make_clip(film, MAIN_TRACK, 4.0).unwrap();
    c.src_in = 10.0; // the passage listened to starts 10 s into the film
    c.src_out = 20.0;
    let cid = p.insert_clip(c);
    app.p = p;
    assert_eq!(app.add_subtitles(cid, &segs), 2);
    let track = app.p.tracks.iter().position(|t| t.name == "Sous-titres").expect("track made");
    let subs: Vec<_> = app.p.clips.iter().filter(|c| c.track == track).cloned().collect();
    assert_eq!(subs.len(), 2);
    assert!((subs[0].start - 4.0).abs() < 1e-9 && (subs[0].duration() - 2.5).abs() < 1e-9);
    assert!((subs[1].start - 9.0).abs() < 1e-9);
    let t = subs[0].text.as_ref().unwrap();
    assert!(t.pos == TextPos::Bottom && t.background);
    // Doing it again replaces them instead of adding more.
    app.add_subtitles(cid, &segs);
    assert_eq!(app.p.clips.iter().filter(|c| c.track == track).count(), 2);
    assert_eq!(app.p.media.iter().filter(|m| m.name == "Sous-titres").count(), 1, "one entry in the files");
    // They show on the picture.
    let mut store = MediaStore::new(TextRenderer::new());
    let text = TextRenderer::new();
    let mut q = app.p.clone();
    q.clips.retain(|c| c.track == track);
    q.width = 320;
    q.height = 180;
    let img = render::render_frame(&q, 5.0, 320, 180, &mut store, &text);
    let lit = (0..320).flat_map(|x| (120..180).map(move |y| (x, y))).filter(|&(x, y)| img.get_pixel(x, y)[0] > 200).count();
    assert!(lit > 100, "white letters at the bottom: {lit}");
}

/// Real speech recognition with a Whisper program and voice model already on this computer
/// (BOBINE_WHISPER, BOBINE_WHISPER_MODEL, BOBINE_SPEECH = a sound file with English speech).
#[test]
#[ignore]
fn whisper_writes_what_is_said() {
    let path = std::env::var("BOBINE_SPEECH").expect("BOBINE_SPEECH");
    let st = crate::transcribe::start(path, 0.0, 11.0, "en", 30, || {});
    let t0 = std::time::Instant::now();
    loop {
        let s = st.lock().unwrap().clone();
        match s {
            crate::transcribe::State::Done(segs) => {
                let all: String = segs.iter().map(|s| s.text.replace('\n', " ")).collect::<Vec<_>>().join(" ");
                eprintln!("{segs:?}");
                assert!(all.to_lowercase().contains("country"), "{all}");
                assert!(segs.len() >= 2 && segs.windows(2).all(|w| w[0].start <= w[1].start));
                break;
            }
            crate::transcribe::State::Failed(e) => panic!("{e}"),
            _ => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }
    eprintln!("done in {:.1} s", t0.elapsed().as_secs_f32());
}

/// .srt subtitle files (CapCut, YouTube…): read whatever their encoding and line endings, and
/// placed as titles at their times; importing again replaces instead of adding.
#[test]
fn srt_files_become_subtitles() {
    let _turn = settings_lock();
    use crate::transcribe::parse_srt;
    let srt = "\u{feff}1\r\n00:00:01,000 --> 00:00:03,500\r\n<i>Bonjour</i> à tous\r\n{\\an8}deuxième ligne\r\n\r\n2\r\n00:00:04,000 --> 00:00:06,000 X1:0\r\nOn y va !\r\n3\r\n00:01:02.5 --> 00:01:04,000\r\nSans ligne vide avant\r\n";
    let segs = parse_srt(srt.as_bytes());
    assert_eq!(segs.len(), 3, "{segs:?}");
    assert_eq!(segs[0].text, "Bonjour à tous\ndeuxième ligne");
    assert_eq!((segs[0].start, segs[0].end), (1.0, 3.5));
    assert_eq!(segs[1].text, "On y va !");
    assert_eq!(segs[2].start, 62.5);
    // Old Windows encoding: « é » is one byte.
    let latin = b"1\n00:00:00,000 --> 00:00:02,000\nCaf\xe9\n";
    assert_eq!(parse_srt(latin)[0].text, "Café");
    assert!(parse_srt(b"pas un fichier de sous-titres").is_empty());

    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: Some(crate::features::Level::Beginner), open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.recovery = None;
    let (p, _) = three_clips();
    app.p = p;
    let dir = std::env::temp_dir().join("bobine-srt-test");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("capcut.srt");
    std::fs::write(&f, srt).unwrap();
    app.import_paths(vec![f.clone()]);
    let track = app.p.tracks.iter().position(|t| t.name == "Sous-titres").expect("track");
    let subs: Vec<_> = app.p.clips.iter().filter(|c| c.track == track).cloned().collect();
    assert_eq!(subs.len(), 3);
    assert!((subs[0].start - 1.0).abs() < 1e-9 && (subs[0].duration() - 2.5).abs() < 1e-9);
    assert_eq!(subs[0].text.as_ref().unwrap().text, "Bonjour à tous\ndeuxième ligne");
    app.import_paths(vec![f]);
    assert_eq!(app.p.clips.iter().filter(|c| c.track == track).count(), 3, "replaced, not doubled");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Files kept with the project: those outside its folder are told apart, copied into
/// « <projet> - fichiers » on request (the project then uses the copies), and found again
/// when the project folder has been moved elsewhere.
#[test]
fn project_files_are_gathered_and_found_again() {
    let _turn = settings_lock();
    use eframe::egui;
    let root = std::env::temp_dir().join(format!("bobine-gather-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (proj, other) = (root.join("Vacances"), root.join("Téléchargements"));
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let png = |path: &std::path::Path, c: u8| image::RgbaImage::from_pixel(8, 8, image::Rgba([c, 0, 0, 255])).save(path).unwrap();
    png(&other.join("plage.png"), 200);
    png(&proj.join("dedans.png"), 100);
    // Another « plage.png », different, already in the files folder: the copy must not replace it.
    let files = proj.join("Été - fichiers");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(files.join("plage.png"), b"autre chose").unwrap();

    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: None, open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.recovery = None;
    let mut p = Project::new(Format::Landscape);
    let img = |p: &mut Project, path: &std::path::Path| p.add_media(Media { id: 0, name: "x".into(), path: Some(path.to_string_lossy().into_owned()), kind: MediaKind::Image, duration: 3600.0, duration_known: true, width: 8, height: 8, has_audio: false, color: [0; 4] });
    let out = img(&mut p, &other.join("plage.png"));
    let inside = img(&mut p, &proj.join("dedans.png"));
    let c = p.make_clip(out, MAIN_TRACK, 0.0).unwrap();
    p.insert_clip(c);
    app.p = p;
    let project = proj.join("Été.bobine");
    app.path = Some(project.clone());
    std::fs::write(&project, serde_json::to_string(&app.p).unwrap()).unwrap();
    let m = |app: &crate::app::App, id| app.p.media(id).unwrap().clone();
    assert!(app.is_outside(&m(&app, out)) && !app.is_outside(&m(&app, inside)));

    app.gather_files(None);
    let mut t = 0.0;
    for _ in 0..200 {
        t += 0.016;
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 854.0)));
        input.time = Some(t);
        let mut o = ctx.run_ui(input, |ui| app.draw(ui));
        o.textures_delta.clear();
        if app.gather_job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let new = m(&app, out).path.unwrap();
    assert_eq!(std::path::Path::new(&new), files.join("plage (2).png"), "copied next to the project, without replacing the other one");
    assert!(other.join("plage.png").exists(), "the original stays");
    assert!(!app.is_outside(&m(&app, out)));
    assert_eq!(m(&app, inside).path.unwrap(), proj.join("dedans.png").to_string_lossy(), "files already inside are left alone");
    assert!(!app.dirty, "project saved with the new places");

    // The project folder moves (USB key, another computer): its files are found again.
    let moved = root.join("Clé USB");
    std::fs::rename(&proj, &moved).unwrap();
    std::fs::remove_dir_all(&other).unwrap();
    app.open_path(moved.join("Été.bobine"));
    assert_eq!(std::path::Path::new(&m(&app, out).path.unwrap()), moved.join("Été - fichiers").join("plage (2).png"));
    assert_eq!(std::path::Path::new(&m(&app, inside).path.unwrap()), moved.join("dedans.png"));
    let _ = std::fs::remove_dir_all(&root);
}

/// « Couper les blancs » on a voice recorded apart (sound track): with « Toutes les pistes »,
/// the film and the titles lose the same moments and everything stays in step; without it, only
/// the voice is cut.
#[test]
fn silences_cut_on_every_track() {
    let _turn = settings_lock();
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = eframe::egui::Context::default();
    let build = || {
        let mut p = Project::new(Format::Landscape);
        let film = p.add_media(Media { id: 0, name: "film".into(), path: Some("/tmp/film.mp4".into()), kind: MediaKind::Video, duration: 20.0, duration_known: true, width: 640, height: 360, has_audio: true, color: [0; 4] });
        let voice = p.add_media(Media { id: 0, name: "voix".into(), path: Some("/tmp/voix.wav".into()), kind: MediaKind::Audio, duration: 10.0, duration_known: true, width: 0, height: 0, has_audio: true, color: [0; 4] });
        let title = p.add_media(Media { id: 0, name: "Titre".into(), path: None, kind: MediaKind::Title, duration: 3600.0, duration_known: true, width: 0, height: 0, has_audio: false, color: [0; 4] });
        let f = p.make_clip(film, MAIN_TRACK, 0.0).unwrap();
        let fid = p.insert_clip(f);
        let son = p.tracks.iter().position(|t| t.kind == TrackKind::Audio).unwrap();
        let v = p.make_clip(voice, son, 0.0).unwrap();
        let vid = p.insert_clip(v);
        let mut t = p.make_clip(title, 1, 2.0).unwrap();
        t.src_out = 4.0; // 2 s – 6 s, across the silence
        let tid = p.insert_clip(t);
        p.markers.push(Marker { time: 12.0, label: "fin".into() });
        (p, fid, vid, tid, voice, son)
    };
    // Silence from 3 s to 5 s in the voice.
    let mut peaks = vec![150u8; 1000];
    for v in &mut peaks[300..500] {
        *v = 1;
    }
    assert!(crate::features::Settings::default().silence_all_tracks, "checked by default");
    let mut v = serde_json::to_value(crate::features::Settings::default()).unwrap();
    v["all_tracks"] = serde_json::json!(false);
    v.as_object_mut().unwrap().remove("silence_all_tracks");
    let old: crate::features::Settings = serde_json::from_value(v).unwrap();
    assert!(old.silence_all_tracks, "checked for people who had settings before, even with « Toutes les pistes » off");
    for all in [true, false] {
        let opts = crate::LaunchOptions { screenshot: None, demo: false, level: Some(crate::features::Level::Intermediate), open: None };
        let mut app = crate::app::App::with_context(&ctx, opts);
        app.recovery = None;
        let (p, fid, vid, tid, voice, son) = build();
        app.p = p;
        app.s.silence_all_tracks = all;
        app.waves.insert(voice, std::sync::Arc::new(peaks.clone()));
        app.silence_preview = Some(vid);
        app.cut_silences(vid);
        let gone = 1.7; // 3.15 s – 4.85 s (margins kept)
        let voices: Vec<_> = app.p.clips.iter().filter(|c| c.track == son).cloned().collect();
        assert_eq!(voices.len(), 2);
        let films: Vec<_> = app.p.clips.iter().filter(|c| c.track == MAIN_TRACK).cloned().collect();
        if all {
            assert_eq!(films.len(), 2, "the film loses the same moment");
            assert!((app.p.duration() - (20.0 - gone)).abs() < 0.01, "{}", app.p.duration());
            let second = films.iter().find(|c| c.id != fid).unwrap();
            let voice2 = voices.iter().find(|c| c.id != vid).unwrap();
            assert!((second.start - voice2.start).abs() < 1e-6 && (second.src_in - 4.85).abs() < 1e-6 && (voice2.src_in - 4.85).abs() < 1e-6, "picture and voice in step");
            let titles: Vec<_> = app.p.clips.iter().filter(|c| c.track == 1).collect();
            assert_eq!(titles.len(), 2, "the title across the silence is split");
            assert!((titles.iter().map(|c| c.duration()).sum::<f64>() - (4.0 - gone)).abs() < 1e-6);
            assert!((app.p.markers[0].time - (12.0 - gone)).abs() < 1e-6, "markers follow");
        } else {
            assert_eq!(films.len(), 1, "only the voice is cut");
            assert_eq!(app.p.clip(tid).unwrap().duration(), 4.0);
        }
    }
}

/// Long films (36 minutes and more): « Tout voir » shows the whole film, and the preview is as
/// sharp as the player on screen (lighter while playing, never bigger than the film).
#[test]
fn long_films_fit_and_preview_follows_the_screen() {
    let _turn = settings_lock();
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: None, open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.recovery = None;
    let mut p = Project::new(Format::Landscape);
    let film = p.add_media(Media { id: 0, name: "film".into(), path: None, kind: MediaKind::Color, duration: 3600.0, duration_known: true, width: 0, height: 0, has_audio: false, color: [1, 2, 3, 255] });
    let mut c = p.make_clip(film, MAIN_TRACK, 0.0).unwrap();
    c.src_out = 36.0 * 60.0;
    p.insert_clip(c);
    app.p = p;
    app.fit_all(1200.0);
    assert!(app.pps * (36.0 * 60.0) <= 1200.0, "whole film on screen: {} px/s", app.pps);
    let ten_hours = 10.0 * 3600.0;
    assert!(crate::app::MIN_PPS * ten_hours <= 1200.0, "even 10 hours fit");

    let size = |long: f32| crate::app::preview_size(&app.p, crate::app::PlayerMode::Project, None, long);
    assert_eq!(size(1500.0), (1500, 843), "large screen: sharp picture");
    assert_eq!(size(4000.0), (1920, 1080), "never bigger than the film");
}

/// How long the picture of a frame takes to put together at playback sizes for large screens.
#[test]
#[ignore]
fn compose_speed_at_screen_sizes() {
    let mut p = Project::new(Format::Landscape);
    let m = p.add_media(Media { id: 0, name: "photo".into(), path: Some("/tmp/z.png".into()), kind: MediaKind::Image, duration: 3600.0, duration_known: true, width: 1920, height: 1080, has_audio: false, color: [0; 4] });
    let c = p.make_clip(m, MAIN_TRACK, 0.0).unwrap();
    p.insert_clip(c);
    let mut store = MediaStore::new(TextRenderer::new());
    store.images.insert(m, std::sync::Arc::new(image::RgbaImage::from_pixel(1920, 1080, image::Rgba([10, 20, 30, 255]))));
    let text = TextRenderer::new();
    for (w, h) in [(480u32, 270u32), (960, 540), (1280, 720), (1920, 1080)] {
        let t0 = std::time::Instant::now();
        for k in 0..10 {
            render::render_frame(&p, k as f64 * 0.04, w, h, &mut store, &text);
        }
        eprintln!("{w}x{h}: {:.1} ms per frame", t0.elapsed().as_secs_f64() * 100.0);
    }
}

/// « ⛶ Plein écran »: the film alone on the screen, controls when the mouse moves, back with
/// Échap or « Quitter le plein écran ».
#[test]
fn fullscreen_preview_and_back() {
    let _turn = settings_lock();
    use eframe::egui;
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: true, level: None, open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.recovery = None;
    let mut t = 0.0;
    let mut step = |app: &mut crate::app::App, events: Vec<egui::Event>| {
        t += 0.016;
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 854.0)));
        input.time = Some(t);
        input.focused = true;
        input.events = events;
        app.test_rects.clear();
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    };
    for _ in 0..3 {
        step(&mut app, vec![]);
    }
    let key = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    step(&mut app, vec![key(egui::Key::F)]);
    step(&mut app, vec![]);
    assert!(app.fullscreen, "F: full screen");
    let r = app.test_rects.iter().find(|(n, _)| n == "fullscreen").map(|x| x.1).expect("film shown alone");
    assert_eq!(r.width(), 1440.0);
    assert!(app.player_px > 1300.0, "sharp picture for the whole screen: {}", app.player_px);
    // The exit button, then Échap.
    let b = app.test_rects.iter().find(|(n, _)| n == "fullscreen_exit").map(|x| x.1).expect("controls shown while paused");
    let c = b.center();
    let btn = |pressed| egui::Event::PointerButton { pos: c, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    step(&mut app, vec![egui::Event::PointerMoved(c)]);
    step(&mut app, vec![btn(true)]);
    step(&mut app, vec![btn(false)]);
    assert!(!app.fullscreen, "button: back to editing");
    assert!(!app.playing, "the click on the button did not start playback");
    app.set_fullscreen(true);
    step(&mut app, vec![]);
    step(&mut app, vec![key(egui::Key::Space)]);
    assert!(app.playing, "Space plays in full screen");
    step(&mut app, vec![key(egui::Key::Escape)]);
    assert!(!app.fullscreen, "Échap: back");
}

/// The window and the panels are kept as they were left (never the full screen), and come back
/// at the next start; a window left on a screen unplugged since is brought back.
#[test]
fn window_and_panels_are_remembered() {
    let _turn = settings_lock();
    use crate::features::WindowState;
    use eframe::egui;
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: true, level: None, open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.recovery = None;
    let mut t = 0.0;
    let mut run = |app: &mut crate::app::App, n: usize, maximized: bool| {
        for _ in 0..n {
            t += 0.05;
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1300.0, 800.0)));
            input.time = Some(t);
            let vp = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            vp.inner_rect = Some(egui::Rect::from_min_size(egui::pos2(130.0, 90.0), egui::vec2(1300.0, 800.0)));
            vp.outer_rect = Some(egui::Rect::from_min_size(egui::pos2(120.0, 60.0), egui::vec2(1320.0, 830.0)));
            vp.maximized = Some(maximized);
            let mut out = ctx.run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
        }
    };
    run(&mut app, 60, false);
    let w = app.s.window.expect("window kept");
    assert_eq!(w, WindowState { size: [1300.0, 800.0], pos: Some([120.0, 60.0]), maximized: false });
    let panels = app.s.panels.expect("panels kept");
    assert!(panels[0] >= 230.0 && panels[2] >= 190.0, "{panels:?}");
    let saved = crate::features::Settings::load();
    assert_eq!(saved.window, Some(w), "written to the settings file");
    // Maximized: remembered, with the normal size kept for later.
    run(&mut app, 5, true);
    assert_eq!(app.s.window.unwrap(), WindowState { maximized: true, ..w });
    // Full screen preview: nothing changes.
    run(&mut app, 2, false);
    let before = app.s.window;
    app.fullscreen = true;
    app.s.window = before;
    run(&mut app, 5, false);
    assert_eq!(app.s.window, before);
    // A window left far away (screen unplugged) or tiny comes back usable.
    let odd = WindowState { size: [300.0, 200.0], pos: Some([25000.0, 40.0]), maximized: false }.usable().unwrap();
    assert_eq!(odd, WindowState { size: [980.0, 620.0], pos: None, maximized: false });
    app.s.window = None;
    app.s.panels = None;
    app.s.save();
}

/// Many clips (as after cutting the blanks of a long video): the FFmpeg command stays short
/// (Windows refuses more than 32 767 characters) and every piece is heard at its place (needs FFmpeg).
#[test]
#[ignore]
fn many_clips_export_short_command() {
    let tools = crate::media::tools().expect("ffmpeg");
    let dir = std::env::temp_dir().join(format!("bobine-many-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // A long film whose loudness tells the second: 0.1 + 0.01 × second.
    let src = dir.join("long nom de fichier pour remplir la ligne de commande.mp4");
    assert!(std::process::Command::new(&tools.ffmpeg)
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", "color=size=64x36:rate=10", "-f", "lavfi", "-i"])
        .arg("aevalsrc=(0.1+0.01*floor(t))*sin(2*PI*440*t):s=48000:d=60")
        .args(["-t", "60", "-c:a", "aac", "-b:a", "192k", "-pix_fmt", "yuv420p"])
        .arg(&src)
        .status()
        .unwrap()
        .success());
    let mut p = Project::new(Format::Landscape);
    let id = p.add_media(crate::media::probe(&src).unwrap());
    let n = 300;
    for k in 0..n {
        let mut c = p.make_clip(id, MAIN_TRACK, k as f64 * 0.2).unwrap();
        c.src_in = (k % 55) as f64 + 0.4;
        c.src_out = c.src_in + 0.2;
        p.clips.push(c);
    }
    let amp = |k: usize| 0.1 + 0.01 * (k % 55) as f64;
    // The old way would have needed one input per clip: far over the limit.
    let parts = crate::mix::parts(&p, 0.0, p.duration());
    assert_eq!(parts.len(), n);
    let mut temps = Vec::new();
    let mixed = crate::mix::premix(parts, &mut temps, &std::sync::atomic::AtomicBool::new(false)).unwrap();
    assert!(mixed.len() <= crate::mix::GROUP && temps.len() == 8, "{} groups", temps.len());
    let g = crate::mix::graph(&mixed, 1);
    let len: usize = g.args.iter().map(|a| a.len() + 3).sum();
    assert!(len < 4000, "command of {len} characters");
    drop(temps);
    // Live playback: a first stretch of at most about 40 clips, then the next.
    let (heard, until) = crate::mix::window(crate::mix::parts(&p, 0.0, p.duration()), 0.0, p.duration());
    assert!(heard.len() <= crate::mix::GROUP && (until - 8.0).abs() < 0.01, "{} clips until {until}", heard.len());
    // The real export, then its sound decoded.
    let out = dir.join("export.mp4");
    let end = p.duration();
    let s = ExportSettings { path: out.to_string_lossy().into_owned(), width: 64, height: 36, fps: 10.0, codec: Codec::H264, crf: 30, audio_kbps: 192, start: 0.0, end };
    let job = export::start(p, MediaStore::new(TextRenderer::new()), s, eframe::egui::Context::default());
    while job.status() == export::JobStatus::Running {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if let export::JobStatus::Failed(e) = job.status() {
        panic!("{e}");
    }
    let o = std::process::Command::new(&tools.ffmpeg).args(["-v", "error", "-i"]).arg(&out).args(["-ac", "1", "-ar", "48000", "-f", "f32le", "-"]).output().unwrap();
    let v: Vec<f32> = o.stdout.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    assert!((v.len() as f64 / 48000.0 - end).abs() < 0.2, "{} s of sound", v.len() as f64 / 48000.0);
    let mut bad = 0;
    for k in 0..n {
        // The middle of each 0.2 s piece.
        let a = ((k as f64 * 0.2 + 0.05) * 48000.0) as usize;
        let b = ((k as f64 * 0.2 + 0.15) * 48000.0) as usize;
        let rms = (v[a..b].iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / (b - a) as f64).sqrt();
        let want = amp(k) / 2f64.sqrt();
        if (rms / want - 1.0).abs() > 0.12 {
            eprintln!("piece {k}: rms {rms:.4}, expected {want:.4}");
            bad += 1;
        }
    }
    assert_eq!(bad, 0, "every piece heard at its place with its loudness");
    let left: Vec<_> = std::fs::read_dir(std::env::temp_dir()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&format!("bobine-{}-", std::process::id()))).collect();
    assert!(left.is_empty(), "temporary files removed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// "Son seulement": an MP3 or WAV file as long as the film, with no picture (needs FFmpeg).
#[test]
#[ignore]
fn sound_only_export() {
    let tools = crate::media::tools().expect("ffmpeg");
    let dir = std::env::temp_dir().join(format!("bobine-sound-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("film.mp4");
    assert!(std::process::Command::new(&tools.ffmpeg)
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc=size=160x90:rate=25", "-f", "lavfi", "-i", "sine=frequency=440", "-t", "2", "-pix_fmt", "yuv420p"])
        .arg(&src)
        .status()
        .unwrap()
        .success());
    let mut p = Project::new(Format::Landscape);
    let id = p.add_media(crate::media::probe(&src).unwrap());
    let c = p.make_clip(id, MAIN_TRACK, 0.0).unwrap();
    p.insert_clip(c);
    // A silent picture after the sound: the file must still last the whole film.
    let still = color_media(&mut p, [200, 30, 30]);
    let mut c = p.make_clip(still, MAIN_TRACK, 2.0).unwrap();
    c.src_out = 1.0;
    p.insert_clip(c);
    let end = p.duration();
    assert!((end - 3.0).abs() < 0.1, "{end}");
    for codec in [Codec::Mp3, Codec::Wav] {
        let out = dir.join(format!("son.{}", codec.extension()));
        let s = ExportSettings { path: out.to_string_lossy().into_owned(), width: 160, height: 90, fps: 25.0, codec, crf: 30, audio_kbps: 192, start: 0.0, end };
        let job = export::start(p.clone(), MediaStore::new(TextRenderer::new()), s, eframe::egui::Context::default());
        while job.status() == export::JobStatus::Running {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if let export::JobStatus::Failed(e) = job.status() {
            panic!("{codec:?}: {e}");
        }
        let o = std::process::Command::new(&tools.ffprobe).args(["-v", "error", "-show_entries", "stream=codec_type,codec_name:format=duration", "-of", "compact"]).arg(&out).output().unwrap();
        let info = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(info.contains("codec_type=audio") && !info.contains("codec_type=video"), "{codec:?}: {info}");
        let back = crate::media::probe(&out).unwrap();
        assert!((back.duration - end).abs() < 0.15, "{codec:?}: {} s", back.duration);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// "🎞 Fluide": the preview makes twice the project's pictures per second (up to 60), the export
/// keeps the project's rate, and the choice is remembered.
#[test]
fn smooth_preview_doubles_rate() {
    let _turn = settings_lock();
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: true, level: None, open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.recovery = None;
    app.set_smooth_preview(false);
    assert_eq!(app.preview_fps(), app.p.fps);
    app.set_smooth_preview(true);
    app.p.fps = 25.0;
    assert_eq!(app.preview_fps(), 50.0);
    app.p.fps = 30.0;
    assert_eq!(app.preview_fps(), 60.0);
    app.p.fps = 60.0;
    assert_eq!(app.preview_fps(), 60.0, "never above 60");
    assert!(crate::features::Settings::load().smooth_preview, "remembered");
    let mut t = 0.0;
    for _ in 0..5 {
        t += 0.016;
        frame_at(&mut app, &ctx, 1440.0, 880.0, t);
    }
    app.set_smooth_preview(false);
    assert!(!crate::features::Settings::load().smooth_preview);
}

/// A 50 pictures/s film: at the project's 25 the preview shows every other picture, with "Fluide"
/// (50) it shows each one, the same video reader switching rate (needs FFmpeg).
#[test]
#[ignore]
fn smooth_preview_shows_every_picture() {
    let tools = crate::media::tools().expect("ffmpeg");
    let dir = std::env::temp_dir().join(format!("bobine-smooth-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("50ips.mp4");
    assert!(std::process::Command::new(&tools.ffmpeg)
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=50", "-t", "2", "-pix_fmt", "yuv420p"])
        .arg(&src)
        .status()
        .unwrap()
        .success());
    let mut p = Project::new(Format::Landscape);
    let id = p.add_media(crate::media::probe(&src).unwrap());
    let c = p.make_clip(id, MAIN_TRACK, 0.0).unwrap();
    p.insert_clip(c);
    let text = TextRenderer::new();
    let mut store = MediaStore::new(text.clone());
    // How many times the picture changes during one second played at 50 requests per second.
    let mut changes = |store: &mut MediaStore, fps: f64| -> usize {
        store.fps = fps;
        p.fps = fps;
        let mut last: Option<Vec<u8>> = None;
        let mut n = 0;
        for k in 0..50 {
            let img = render::render_frame(&p, 0.5 + k as f64 * 0.02 + 0.005, 160, 90, store, &text).into_raw();
            if last.as_ref().is_some_and(|l| *l != img) {
                n += 1;
            }
            last = Some(img);
        }
        n
    };
    let slow = changes(&mut store, 25.0);
    let smooth = changes(&mut store, 50.0);
    eprintln!("25/s: {slow} changes, 50/s: {smooth} changes");
    assert!((23..=26).contains(&slow), "25/s: {slow}");
    assert!(smooth >= 47, "50/s: {smooth}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// "Interface compacte": on by itself at the Expert level, a choice in ⚙ Outils wins over the
/// level, and the window draws in both forms at several sizes without the left panel growing.
#[test]
fn compact_interface_follows_level_and_choice() {
    let _turn = settings_lock();
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let mut s = crate::features::Settings::default();
    s.set_level(crate::features::Level::Beginner);
    assert!(!s.compact());
    s.set_level(crate::features::Level::Expert);
    assert!(s.compact(), "on by itself at the Expert level");
    s.compact_ui = Some(false);
    assert!(!s.compact(), "the person's choice wins");
    s.set_level(crate::features::Level::Beginner);
    s.compact_ui = Some(true);
    assert!(s.compact());
    let ctx = eframe::egui::Context::default();
    for compact in [false, true] {
        let opts = crate::LaunchOptions { screenshot: None, demo: true, level: Some(crate::features::Level::Expert), open: None };
        let mut app = crate::app::App::with_context(&ctx, opts);
        app.recovery = None;
        app.s.compact_ui = Some(compact);
        let mut t = 0.0;
        for (w, h) in [(1440.0, 880.0), (1100.0, 700.0), (1920.0, 1080.0)] {
            for _ in 0..6 {
                t += 0.016;
                frame_at(&mut app, &ctx, w, h, t);
            }
        }
        let card = app.test_rects.iter().rev().find(|(n, _)| n.starts_with("card")).map(|(_, r)| *r).expect("a file card");
        assert!(card.width() < 330.0, "left panel kept its size ({} px)", card.width());
    }
}

/// Filmstrip grid: powers of two, at least 1/25 s, snapping to the nearest grid time.
#[test]
fn filmstrip_grid() {
    use crate::filmstrip::{grid, snap};
    assert_eq!(grid(1.0), 1.0);
    assert_eq!(grid(3.1), 4.0);
    assert_eq!(grid(0.001), 0.04);
    assert_eq!(snap(5.3, 2.0), 6.0);
    assert_eq!(snap(-1.0, 2.0), 0.0);
}

/// The timeline shows a long video at several moments, not one repeated picture (needs FFmpeg).
#[test]
#[ignore]
fn filmstrip_shows_the_film_along_the_clip() {
    let _turn = settings_lock();
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let tools = crate::media::tools().expect("ffmpeg");
    let dir = std::env::temp_dir().join(format!("bobine-strip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("film.mp4");
    assert!(std::process::Command::new(&tools.ffmpeg)
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25", "-t", "60", "-pix_fmt", "yuv420p"])
        .arg(&src)
        .status()
        .unwrap()
        .success());
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: Some(crate::features::Level::Beginner), open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.recovery = None;
    let id = app.p.add_media(crate::media::probe(&src).unwrap());
    let c = app.p.make_clip(id, MAIN_TRACK, 0.0).unwrap();
    app.p.insert_clip(c);
    app.rev += 1;
    let mut t = 0.0;
    let start = std::time::Instant::now();
    frame_at(&mut app, &ctx, 1440.0, 880.0, 0.0);
    app.fit_all(1200.0);
    while app.film.count(id) < 8 && start.elapsed().as_secs() < 30 {
        t += 0.05;
        frame_at(&mut app, &ctx, 1440.0, 880.0, t);
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let n = app.film.count(id);
    eprintln!("{n} pictures in {:.1} s", start.elapsed().as_secs_f32());
    assert!(n >= 8, "only {n} different pictures along the clip");
    if let Ok(keep) = std::env::var("BOBINE_KEEP") {
        std::fs::write(keep, serde_json::to_string(&app.p).unwrap()).unwrap();
        return;
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A main-track clip of `len` seconds from a colour, placed at the end.
fn colour_clip(p: &mut Project, rgb: [u8; 3], len: f64) -> u64 {
    let m = color_media(p, rgb);
    let start = p.track_end(MAIN_TRACK);
    let mut c = p.make_clip(m, MAIN_TRACK, start).unwrap();
    c.src_out = len;
    p.insert_clip(c)
}

/// A sound file clip on a sound track, across the whole film (like a separated sound).
fn sound_under(p: &mut Project, len: f64) -> u64 {
    let id = p.add_media(Media { id: 0, name: "son.wav".into(), path: Some("/tmp/son.wav".into()), kind: MediaKind::Audio, duration: 600.0, duration_known: true, width: 0, height: 0, has_audio: true, color: [0; 4] });
    let tr = p.first_track_of(TrackKind::Audio, false).unwrap_or_else(|| {
        p.tracks.push(Track { name: "Son".into(), kind: TrackKind::Audio, muted: false, hidden: false, locked: false });
        p.tracks.len() - 1
    });
    let mut c = p.make_clip(id, tr, 0.0).unwrap();
    c.src_out = len;
    p.insert_clip(c)
}

/// Inserting a picture in the middle of a clip: the clip is cut there, the rest moves right,
/// and the sound underneath is cut and moved too, so it stays with its picture.
#[test]
fn insert_in_the_middle_keeps_sound_in_place() {
    let mut p = Project::new(Format::Landscape);
    let a = colour_clip(&mut p, [200, 0, 0], 10.0);
    let snd = sound_under(&mut p, 10.0);
    let pic = color_media(&mut p, [0, 0, 200]);
    let mut c = p.make_clip(pic, MAIN_TRACK, 4.0).unwrap();
    c.src_out = 3.0;
    let id = p.insert_at(c, 4.0, true);
    let order = p.main_order();
    assert_eq!(order.len(), 3, "the clip was cut in two around the picture");
    assert_eq!(order[0], a);
    assert_eq!(order[1], id);
    let ins = p.clip(id).unwrap();
    assert!((ins.start - 4.0).abs() < 1e-6 && (ins.duration() - 3.0).abs() < 1e-6);
    let right = p.clip(order[2]).unwrap();
    assert!((right.start - 7.0).abs() < 1e-6 && (right.src_in - 4.0).abs() < 1e-6, "rest at 7 s, from 4 s of the source");
    assert!((p.duration() - 13.0).abs() < 1e-6);
    // The sound: first part 0–4 s, second part (from 4 s of the file) moved to 7 s.
    let parts: Vec<&Clip> = p.clips.iter().filter(|c| c.media == p.clip(snd).map(|s| s.media).unwrap()).collect();
    assert_eq!(parts.len(), 2);
    let late = parts.iter().find(|c| c.start > 1.0).unwrap();
    assert!((late.start - 7.0).abs() < 1e-6 && (late.src_in - 4.0).abs() < 1e-6, "sound part at {} from {}", late.start, late.src_in);
    // Inserting at the very start and at the end.
    let mut c = p.make_clip(pic, MAIN_TRACK, 0.0).unwrap();
    c.src_out = 2.0;
    let first = p.insert_at(c, 0.0, true);
    assert_eq!(p.main_order()[0], first);
    assert!((p.duration() - 15.0).abs() < 1e-6);
    let mut c = p.make_clip(pic, MAIN_TRACK, 0.0).unwrap();
    c.src_out = 1.0;
    let last = p.insert_at(c, p.duration(), true);
    assert_eq!(*p.main_order().last().unwrap(), last);
}

/// A black hole left by a deletion: a picture dropped on it takes its exact place, and
/// lengthening the clip before it eats into it instead of pushing the rest of the film.
#[test]
fn black_hole_is_filled_and_eaten() {
    let mut p = Project::new(Format::Landscape);
    let a = colour_clip(&mut p, [200, 0, 0], 4.0);
    let b = colour_clip(&mut p, [0, 200, 0], 3.0);
    let c = colour_clip(&mut p, [0, 0, 200], 5.0);
    sound_under(&mut p, 12.0);
    p.delete_clips(&[b]);
    let order = p.main_order();
    let gap = p.clip(order[1]).unwrap().clone();
    assert!(p.is_filler(&gap) && (gap.duration() - 3.0).abs() < 1e-6, "a 3 s black hole");
    // Lengthen the clip before by 1 s: the hole becomes 2 s, the last clip does not move.
    let o = p.clip(a).unwrap().clone();
    let f = p.filler_next_to(a, true).expect("hole after the first clip");
    p.clip_mut(a).unwrap().src_out += 1.0;
    p.set_filler_len(&f, f.duration() - 1.0);
    p.pack();
    assert!((p.clip(c).unwrap().start - 7.0).abs() < 1e-6, "the rest stays in place");
    assert!((p.clip(gap.id).unwrap().duration() - 2.0).abs() < 1e-6);
    // Shorter again than at first: the hole grows back.
    p.clip_mut(a).unwrap().src_out = o.src_out - 0.5;
    p.set_filler_len(&f, f.duration() + 0.5);
    p.pack();
    assert!((p.clip(c).unwrap().start - 7.0).abs() < 1e-6);
    p.clip_mut(a).unwrap().src_out = o.src_out;
    p.set_filler_len(&f, f.duration());
    p.pack();
    // Fill it with a picture: exact length, nothing else moves.
    let pic = color_media(&mut p, [250, 250, 0]);
    let id = p.fill_gap(gap.id, pic).unwrap();
    let filled = p.clip(id).unwrap();
    assert!((filled.start - 4.0).abs() < 1e-6 && (filled.duration() - 3.0).abs() < 1e-6, "{} {}", filled.start, filled.duration());
    assert!((p.clip(c).unwrap().start - 7.0).abs() < 1e-6);
    assert!(!p.clips.iter().any(|x| p.is_filler(x)), "no hole left");
    // Eaten completely: the hole disappears and comes back when the trim goes back.
    let mut q = Project::new(Format::Landscape);
    let a = colour_clip(&mut q, [200, 0, 0], 4.0);
    let b = colour_clip(&mut q, [0, 200, 0], 1.0);
    colour_clip(&mut q, [0, 0, 200], 5.0);
    sound_under(&mut q, 10.0);
    q.delete_clips(&[b]);
    let f = q.filler_next_to(a, true).unwrap();
    q.set_filler_len(&f, 0.0);
    assert!(q.clip(f.id).is_none());
    q.set_filler_len(&f, 0.5);
    assert!((q.clip(f.id).unwrap().duration() - 0.5).abs() < 1e-6);
}

/// The library: a project's file is copied into it, listed there, and found again from
/// another project; sub-folders count, other files do not.
#[test]
fn library_shares_files_between_projects() {
    let _turn = settings_lock();
    std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join("bobine-cfg-test"));
    let base = std::env::temp_dir().join(format!("bobine-lib-{}", std::process::id()));
    let lib = base.join("bibliothèque");
    std::fs::create_dir_all(&base).unwrap();
    let logo = base.join("logo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255])).save(&logo).unwrap();
    let ctx = eframe::egui::Context::default();
    let opts = crate::LaunchOptions { screenshot: None, demo: false, level: None, open: None };
    let mut app = crate::app::App::with_context(&ctx, opts);
    app.recovery = None;
    app.s.library_dir = Some(lib.to_string_lossy().into_owned());
    let id = app.p.add_media(crate::media::probe(&logo).unwrap());
    app.add_to_library(&[id]);
    let mut t = 0.0;
    while !lib.join("logo.png").exists() && t < 5.0 {
        t += 0.05;
        frame_at(&mut app, &ctx, 1440.0, 880.0, t);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(lib.join("logo.png").exists(), "copied into the library");
    // Other files of the folder: a sound in a sub-folder counts, a text file does not.
    std::fs::create_dir_all(lib.join("musiques")).unwrap();
    std::fs::write(lib.join("musiques").join("fond.mp3"), b"x").unwrap();
    std::fs::write(lib.join("notes.txt"), b"x").unwrap();
    app.refresh_library(true);
    let names: Vec<&str> = app.library.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["fond.mp3", "logo.png"]);
    assert_eq!(app.library[0].icon, "🎵");
    // The library view draws, in both interfaces.
    app.show_library = true;
    for compact in [false, true] {
        app.s.compact_ui = Some(compact);
        for _ in 0..3 {
            t += 0.05;
            frame_at(&mut app, &ctx, 1440.0, 880.0, t);
        }
    }
    assert_eq!(crate::library::size_text(12_345_678), "12,3 Mo");
    let _ = std::fs::remove_dir_all(&base);
}
