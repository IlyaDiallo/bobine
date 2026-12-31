#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod anim;
mod app;
mod audio;
mod desktop;
mod emoji;
mod export;
mod icon;
mod insert;
mod library;
mod features;
mod gather;
mod ffmpeg_install;
mod filmstrip;
mod mix;
mod mlt;
mod media;
mod model;
mod preview;
mod render;
mod safety;
mod silence;
mod thumb;
mod transcribe;
#[cfg(test)]
mod tests;
mod ui_dialogs;
mod ui_inspector;
mod ui_thumb;
mod ui_panels;
mod ui_timeline;
mod unzip;
mod updater;

use eframe::egui;

pub struct LaunchOptions {
    pub screenshot: Option<std::path::PathBuf>,
    pub demo: bool,
    pub level: Option<features::Level>,
    pub open: Option<std::path::PathBuf>,
}

fn main() -> eframe::Result {
    safety::install_crash_log();
    let mut opts = LaunchOptions { screenshot: None, demo: false, level: None, open: None };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--screenshot" => opts.screenshot = args.next().map(Into::into),
            "--demo" => opts.demo = true,
            "--level" => {
                opts.level = match args.next().as_deref() {
                    Some("debutant") | Some("beginner") => Some(features::Level::Beginner),
                    Some("intermediaire") | Some("intermediate") => Some(features::Level::Intermediate),
                    Some("expert") => Some(features::Level::Expert),
                    _ => None,
                }
            }
            other if !other.starts_with("--") => opts.open = Some(other.into()),
            _ => {}
        }
    }

    let shot = opts.screenshot.is_some();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Bobine – montage vidéo")
        .with_app_id("bobine")
        .with_inner_size([1440.0, 880.0])
        .with_min_inner_size([980.0, 620.0])
        .with_icon(std::sync::Arc::new(icon::window_icon()));
    // The window as it was left last time (not for check pictures, always the same size).
    if !shot {
        if let Some(w) = features::Settings::load().window.and_then(|w| w.usable()) {
            viewport = viewport.with_inner_size(w.size).with_maximized(w.maximized);
            if let Some(p) = w.pos {
                viewport = viewport.with_position(p);
            }
        }
    }
    if shot {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut native = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if shot {
        native.event_loop_builder = Some(Box::new(|b| {
            use eframe::egui_winit::winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    if !shot {
        safety::start_session();
        desktop::register();
    }
    let r = eframe::run_native("bobine", native, Box::new(move |cc| Ok(Box::new(app::App::new(cc, opts)))));
    if let Err(e) = &r {
        safety::log(&format!("la fenêtre s'est arrêtée sur une erreur : {e}"));
    } else if !shot {
        safety::end_session();
    }
    r
}
