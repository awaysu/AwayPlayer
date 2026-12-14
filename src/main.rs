#![windows_subsystem = "windows"]
#![allow(non_snake_case)] // the binary (and so the crate) is named AwayVideoPlayer
//! AwayMPEG Player — a Windows 95 style MPEG / VCD player powered by libmpv.

mod app;
mod audio;
mod dialog;
mod dialogs;
mod gfx;
mod i18n;
mod icons;
mod menu;
mod mpv;
mod osd;
mod panel;
mod playlist;
mod settings;
mod skin;
mod sr;
mod update;
mod util;
mod zoom;

fn main() {
    // write panics to %APPDATA%\AwayMPEG\crash.log (a GUI app has no console)
    std::panic::set_hook(Box::new(|info| {
        let path = settings::data_dir().join("crash.log");
        let bt = std::backtrace::Backtrace::force_capture();
        let _ = std::fs::write(path, format!("{info}\n{bt}"));
    }));
    app::run();
}
