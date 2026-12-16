//! Rustle for Android TV (the `tv/` package). The same playback, sign-in-free browsing,
//! search and lyrics code as the desktop app, under screens made for a remote control
//! (`tv/mod.rs`). The desktop app's own screens are not part of it.
//!
//! It also builds as a desktop program, for trying the TV screens with a keyboard.

// The shared modules carry much that only the desktop screens use.
#![allow(dead_code, unused_imports, unused_macros)]

#[macro_use]
mod i18n;
mod addons;
mod airplay;
mod art;
mod audio;
mod backdrop;
mod backend;
mod cache;
mod canvas;
mod downloads;
mod hls;
#[cfg(windows)]
mod hwvideo;
mod images;
mod innertube;
mod jsc;
mod locale;
mod login;
mod lyrics;
mod model;
mod node;
mod opus;
mod preset;
mod proxy;
mod quality;
mod server;
mod shader;
mod sponsorblock;
mod stream;
mod theme;
mod translate;
mod update;
mod video;
mod vault;
mod webmusic;
mod ytdlp;
mod ytm;
mod ytmapi;

mod ui {
    #[path = "mood_art.rs"]
    mod mood_art;
    pub(crate) use mood_art::pick as mood_art_pick;
}

mod tv;

pub fn unix_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Seconds since 1970, by the system clock.
pub fn unix_secs() -> u64 {
    unix_ms() / 1000
}

/// The TV screens in a desktop window, with a keyboard standing in for the remote.
#[cfg(not(target_os = "android"))]
pub fn run_desktop() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,rustle_tv=info")).init();
    let data = std::env::var_os("YTM_DATA_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("rustle-tv"));
    let options = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_title("Rustle TV").with_inner_size([960.0, 540.0]), ..Default::default() };
    tv::run(options, data)
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("rustle"));
    let Some(data) = app.internal_data_path() else {
        log::error!("no folder for the app's data");
        return;
    };
    prepare(&data);
    // OpenGL, which every Android TV has; some have no Vulkan.
    let options = eframe::NativeOptions { android_app: Some(app), renderer: eframe::Renderer::Glow, ..Default::default() };
    if let Err(e) = tv::run(options, data) {
        log::error!("{e}");
    }
}

/// What the shared code takes for granted on a desktop, pointed somewhere that works
/// inside an Android app.
#[cfg(target_os = "android")]
fn prepare(data: &std::path::Path) {
    let tmp = data.join("tmp");
    let _ = std::fs::create_dir_all(&tmp);
    // OpenSSL is built in and doesn't know Android's certificates, whose folder is named
    // the old way: hand them over as one file.
    let bundle = data.join("certificates.pem");
    let mut pem = Vec::new();
    for dir in ["/apex/com.android.conscrypt/cacerts", "/system/etc/security/cacerts"] {
        for file in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if let Ok(mut certificate) = std::fs::read(file.path()) {
                pem.append(&mut certificate);
                pem.push(b'\n');
            }
        }
        if !pem.is_empty() {
            break;
        }
    }
    if let Err(e) = std::fs::write(&bundle, &pem) {
        log::warn!("certificates: {e}");
    }
    // SAFETY: the first thing the app does, before it starts any thread of its own.
    unsafe {
        std::env::set_var("HOME", data);
        std::env::set_var("TMPDIR", &tmp);
        std::env::set_var("SSL_CERT_FILE", &bundle);
    }
}
