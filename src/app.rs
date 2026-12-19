//! Main window, application state and playback logic.
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::dialog;
use crate::dialogs;
use crate::gfx::*;
use crate::i18n::{self, tr};
use crate::icons;
use crate::menu::{self, MItem};
use crate::mpv::{self, Mpv, PVal};
use crate::panel;
use crate::playlist;
use crate::settings::{self, Settings};
use crate::skin::{self, Skin};
use crate::util::*;

pub const MAIN_CLASS: &str = "AwayMPEG.Main";
pub const VIDEO_CLASS: &str = "AwayMPEG.Video";
pub const TIP_CLASS: &str = "AwayMPEG.Tip";
pub const WM_MPV: u32 = WM_APP + 1;
pub const WM_TRAY: u32 = WM_APP + 2;
pub const WM_CTXMENU: u32 = WM_APP + 3;
pub const WM_UPDATE: u32 = WM_APP + 4;
pub const WM_COVER: u32 = WM_APP + 5;
const TIMER_UI: usize = 1;
const COPYDATA_OPEN: usize = 0x4157_4159;

pub mod id {
    pub const OPEN: u32 = 100;
    pub const OPEN_FOLDER: u32 = 101;
    pub const OPEN_URL: u32 = 102;
    pub const CLOSE: u32 = 103;
    pub const EXIT: u32 = 104;
    pub const RECENT_CLEAR: u32 = 105;
    pub const RECENT0: u32 = 110;
    pub const PLAYPAUSE: u32 = 200;
    pub const STOP: u32 = 201;
    pub const SEEK0: u32 = 202; // 202..=209: -5 +5 -30 +30 -60 +60 -600 +600
    pub const PREV: u32 = 210;
    pub const NEXT: u32 = 211;
    pub const REPEAT: u32 = 212;
    pub const SPEED0: u32 = 220;
    pub const SIZE50: u32 = 300;
    pub const SIZE100: u32 = 301;
    pub const SIZE200: u32 = 302;
    pub const FULLSCREEN: u32 = 303;
    pub const ASPECT0: u32 = 310;
    pub const ONTOP: u32 = 320;
    pub const PANEL: u32 = 321;
    pub const STATUS: u32 = 322;
    pub const PLAYLIST: u32 = 323;
    pub const INFO: u32 = 324;
    pub const LANG_ZH: u32 = 400;
    pub const SKIN_CLASSIC: u32 = 990;
    pub const SKIN_BLUE: u32 = 991;
    pub const LANG_EN: u32 = 401;
    pub const LOAD_SUB: u32 = 402;
    pub const VOL_UP: u32 = 403;
    pub const VOL_DOWN: u32 = 404;
    pub const MUTE: u32 = 405;
    pub const VOL_SET0: u32 = 410;
    pub const ADELAY_M: u32 = 420;
    pub const ADELAY_P: u32 = 421;
    pub const ADELAY_0: u32 = 422;
    pub const SDELAY_M: u32 = 423;
    pub const SDELAY_P: u32 = 424;
    pub const SDELAY_0: u32 = 425;
    pub const VIDEO_SETTINGS: u32 = 430;
    pub const PREFS: u32 = 431;
    pub const SUB_OFF: u32 = 499;
    pub const ABOUT: u32 = 500;
    pub const CHECK_UPDATE: u32 = 501;
    pub const HOMEPAGE: u32 = 502;
    pub const TRAY_RESTORE: u32 = 600;
    pub const AUDIO_TRACK0: u32 = 1100;
    pub const SUB_TRACK0: u32 = 1200;
}

pub const SEEKS: [f64; 8] = [-5.0, 5.0, -30.0, 30.0, -60.0, 60.0, -600.0, 600.0];
pub const SPEEDS: [f64; 8] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 4.0, 8.0];
pub const ASPECTS: [(&str, &str); 5] = [("Auto", "-1"), ("4:3", "4:3"), ("16:9", "16:9"), ("21:9", "2.333"), ("Stretch", "-1")];

// mpv property observer ids
mod pid {
    pub const TIME: u64 = 1;
    pub const DURATION: u64 = 2;
    pub const PAUSE: u64 = 3;
    pub const VOLUME: u64 = 4;
    pub const MUTE: u64 = 5;
    pub const IDLE: u64 = 6;
    pub const EOF: u64 = 7;
    pub const WIDTH: u64 = 8;
    pub const HEIGHT: u64 = 9;
    pub const FPS: u64 = 10;
    pub const SPEED: u64 = 11;
    pub const VCODEC: u64 = 13;
    pub const ACODEC: u64 = 14;
    pub const TITLE: u64 = 15;
    pub const ADELAY: u64 = 17;
    pub const SDELAY: u64 = 18;
    pub const DWIDTH: u64 = 19;
    pub const DHEIGHT: u64 = 20;
}

pub struct Layout {
    pub frame: i32,
    pub title: RECT,
    pub menubar: RECT,
    pub video_outer: RECT,
    pub video: RECT,
    pub panel: RECT,
    pub status: RECT,
}

pub struct App {
    pub hinst: HINSTANCE,
    pub hwnd: HWND,
    pub panel: HWND,
    pub video: HWND,
    pub tip: HWND,
    pub icon_big: HICON,
    pub icon_small: HICON,
    pub mpv: Option<Mpv>,
    pub dpi: u32,
    pub s: f32,
    pub k: i32,
    pub font: HFONT,
    pub font_bold: HFONT,
    pub text_h: i32,
    /// playlist fonts (1.4x)
    pub font_list: HFONT,
    pub font_list_bold: HFONT,
    /// cover and spectrum shown for sound files
    pub audio: crate::audio::State,
    /// big time display of the blue skin
    pub font_time: HFONT,
    /// caption / menu bar item under the mouse (blue skin only)
    cap_hot: Option<usize>,
    menu_hot: Option<usize>,
    pub text_h_list: i32,
    pub cfg: Settings,

    pub playlist: Vec<String>,
    pub cur: Option<usize>,
    pub loaded: bool,
    pub time: f64,
    pub dur: f64,
    pub paused: bool,
    /// the last single click on the fullscreen video toggled play/pause (undone by a double-click)
    pub click_paused: bool,
    pub stopped: bool,
    pub eof: bool,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub vw: i64,
    pub vh: i64,
    pub dw: i64,
    pub dh: i64,
    pub fps: f64,
    pub vcodec: String,
    pub acodec: String,
    pub media_title: String,
    pub audio_delay: f64,
    pub sub_delay: f64,
    pub aspect: usize,
    pub eq: [i32; 5],

    pub fullscreen: bool,
    pub fs_place: WINDOWPLACEMENT,
    pub fs_style: u32,
    pub fs_panel: bool,
    /// playlist was revealed by the right screen edge in fullscreen (auto-hides)
    pub fs_auto_playlist: bool,
    /// the playlist was last placed inside the video area (maximized / fullscreen)
    pub playlist_inside: bool,
    pub active: bool,
    pub menu_open: Option<usize>,
    pub cap_down: Option<usize>,
    pub cap_inside: bool,
    pub in_tray: bool,
    pub lcd_msg: Option<(String, Instant)>,
    pub last_sec: i64,
    pub last_thumb: i32,
    pub load_error: Option<String>,

    // panel interaction
    pub p_pressed: Option<usize>,
    pub p_inside: bool,
    pub seek_drag: Option<f64>,
    pub vol_drag: bool,
    pub last_seek: Instant,
    pub tip_btn: Option<usize>,
    pub tip_since: Instant,
    pub tip_shown: bool,
    pub tip_text: String,

    pub playlist_wnd: HWND,
    /// the playlist window is (or opens) in edit mode
    pub edit_mode: bool,
    /// edit mode: file path -> category 1..=6 it will be moved to
    pub tags: std::collections::HashMap<String, u8>,
    /// edit mode view: 0 untagged (original folder), 1..=6 a category, 7 everything
    pub edit_view: u8,
    pub modal: u32,
}

static mut APP: *mut App = null_mut();

pub fn app() -> &'static mut App {
    unsafe { &mut *APP }
}
fn app_ready() -> bool {
    unsafe { !APP.is_null() }
}

impl App {
    fn new(hinst: HINSTANCE, cfg: Settings) -> App {
        let vol = cfg.volume as f64;
        App {
            hinst,
            hwnd: null_mut(),
            panel: null_mut(),
            video: null_mut(),
            tip: null_mut(),
            icon_big: null_mut(),
            icon_small: null_mut(),
            mpv: None,
            dpi: 96,
            s: 1.0,
            k: 1,
            font: null_mut(),
            font_bold: null_mut(),
            text_h: 13,
            font_list: null_mut(),
            font_list_bold: null_mut(),
            audio: crate::audio::State::new(),
            font_time: null_mut(),
            cap_hot: None,
            menu_hot: None,
            text_h_list: 18,
            cfg,
            playlist: Vec::new(),
            cur: None,
            loaded: false,
            time: 0.0,
            dur: 0.0,
            paused: false,
            click_paused: false,
            stopped: false,
            eof: false,
            volume: vol,
            muted: false,
            speed: 1.0,
            vw: 0,
            vh: 0,
            dw: 0,
            dh: 0,
            fps: 0.0,
            vcodec: String::new(),
            acodec: String::new(),
            media_title: String::new(),
            audio_delay: 0.0,
            sub_delay: 0.0,
            aspect: 0,
            eq: [0; 5],
            fullscreen: false,
            fs_place: unsafe { std::mem::zeroed() },
            fs_style: 0,
            fs_panel: false,
            fs_auto_playlist: false,
            playlist_inside: false,
            active: true,
            menu_open: None,
            cap_down: None,
            cap_inside: false,
            in_tray: false,
            lcd_msg: None,
            last_sec: -1,
            last_thumb: -1,
            load_error: None,
            p_pressed: None,
            p_inside: false,
            seek_drag: None,
            vol_drag: false,
            last_seek: Instant::now(),
            tip_btn: None,
            tip_since: Instant::now(),
            tip_shown: false,
            tip_text: String::new(),
            playlist_wnd: null_mut(),
            edit_mode: false,
            tags: std::collections::HashMap::new(),
            edit_view: 0,
            modal: 0,
        }
    }

    pub fn px(&self, v: i32) -> i32 {
        ((v as f32) * self.s).round() as i32
    }

    unsafe fn set_dpi(&mut self, dpi: u32) {
        self.dpi = dpi.max(96);
        self.s = self.dpi as f32 / 96.0;
        self.k = (self.s + 0.01).floor().max(1.0) as i32;
        self.make_fonts();
    }

    pub unsafe fn make_fonts(&mut self) {
        if !self.font.is_null() {
            DeleteObject(self.font as HGDIOBJ);
            DeleteObject(self.font_bold as HGDIOBJ);
            DeleteObject(self.font_list as HGDIOBJ);
            DeleteObject(self.font_list_bold as HGDIOBJ);
            DeleteObject(self.font_time as HGDIOBJ);
        }
        let blue = skin::blue();
        let (face, size) = match (blue, i18n::zh()) {
            (false, true) => ("PMingLiU", 12),
            (false, false) => ("Microsoft Sans Serif", 11),
            (true, true) => ("Microsoft JhengHei UI", 12),
            (true, false) => ("Segoe UI", 12),
        };
        let height = -self.px(size);
        let list_height = -((self.px(size) as f32) * skin::pick(1.4, 1.2)).round() as i32;
        let mk_f = |face: &str, height: i32, weight: i32| {
            let mut lf: LOGFONTW = std::mem::zeroed();
            lf.lfHeight = height;
            lf.lfWeight = weight;
            lf.lfCharSet = DEFAULT_CHARSET as u8;
            lf.lfQuality = if blue { CLEARTYPE_QUALITY } else { NONANTIALIASED_QUALITY } as u8;
            let f = ws(face);
            lf.lfFaceName[..f.len()].copy_from_slice(&f);
            CreateFontIndirectW(&lf)
        };
        let mk_h = |height: i32, weight: i32| mk_f(face, height, weight);
        self.font = mk_h(height, 400);
        self.font_bold = mk_h(height, 700);
        self.font_list = mk_h(list_height, 400);
        self.font_list_bold = mk_h(list_height, 700);
        self.font_time = mk_f("Segoe UI Semibold", -self.px(21), 600);
        let dc = GetDC(null_mut());
        let old = SelectObject(dc, self.font as HGDIOBJ);
        let mut tm: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(dc, &mut tm);
        self.text_h = tm.tmHeight;
        SelectObject(dc, self.font_list as HGDIOBJ);
        GetTextMetricsW(dc, &mut tm);
        self.text_h_list = tm.tmHeight;
        SelectObject(dc, old);
        ReleaseDC(null_mut(), dc);
    }

    pub fn maximized(&self) -> bool {
        unsafe { IsZoomed(self.hwnd) != 0 }
    }

    /// Width taken from the video by a pinned playlist (maximized / fullscreen only);
    /// an unpinned playlist floats over the video instead.
    pub fn playlist_room(&self, client_w: i32) -> i32 {
        if self.playlist_wnd.is_null() || !self.cfg.playlist_pin || !(self.fullscreen || self.maximized()) {
            return 0;
        }
        let mut pr = empty();
        unsafe { GetWindowRect(self.playlist_wnd, &mut pr) };
        rw(&pr).min(client_w / 2)
    }

    pub fn layout(&self) -> Layout {
        let mut c = empty();
        unsafe { GetClientRect(self.hwnd, &mut c) };
        let mut l = Layout { frame: 0, title: empty(), menubar: empty(), video_outer: empty(), video: empty(), panel: empty(), status: empty() };
        if self.fullscreen {
            let ph = if self.fs_panel { panel::height() } else { 0 };
            l.panel = rc(0, c.bottom - ph, c.right, c.bottom);
            // a pinned playlist sits at the right; the video shrinks to the left so nothing is covered
            let pw = self.playlist_room(c.right);
            l.video = rc(0, 0, c.right - pw, c.bottom - ph);
            l.video_outer = l.video;
            return l;
        }
        let f = if self.maximized() { 0 } else { self.px(4).max(3 * self.k) };
        l.frame = f;
        let inner = deflate(&c, f);
        let mut y = inner.top;
        l.title = rc(inner.left, y, inner.right, y + self.px(skin::pick(18, 30)));
        y = l.title.bottom;
        l.menubar = rc(inner.left, y, inner.right, y + self.px(skin::pick(19, 26)).max(self.text_h + self.px(6)));
        y = l.menubar.bottom;
        let mut b = inner.bottom;
        if self.cfg.show_status {
            l.status = rc(inner.left, b - self.px(skin::pick(20, 24)).max(self.text_h + self.px(7)), inner.right, b);
            b = l.status.top;
        }
        if self.cfg.show_panel {
            l.panel = rc(inner.left, b - panel::height(), inner.right, b);
            b = l.panel.top;
        }
        let pw = self.playlist_room(rw(&inner));
        l.video_outer = rc(inner.left, y, inner.right - pw, b.max(y + 4 * self.k));
        l.video = deflate(&l.video_outer, skin::pick(2, 1) * self.k);
        l
    }

    /// Non-video height/width added around the video picture (for size presets / min size).
    pub fn chrome_size(&self) -> (i32, i32) {
        let mut wr = empty();
        unsafe { GetWindowRect(self.hwnd, &mut wr) };
        let l = self.layout();
        (rw(&wr) - rw(&l.video), rh(&wr) - rh(&l.video))
    }

    pub fn caption_buttons(&self, t: &RECT) -> [RECT; 3] {
        let bw = self.px(skin::pick(16, 34));
        let bh = self.px(skin::pick(14, 24));
        let top = t.top + (rh(t) - bh) / 2;
        let close = rc(t.right - self.px(2) - bw, top, t.right - self.px(2), top + bh);
        let max = rc(close.left - self.px(2) - bw, top, close.left - self.px(2), top + bh);
        let min = rc(max.left - bw, top, max.left, top + bh);
        [min, max, close]
    }

    pub fn menu_labels() -> [&'static str; 5] {
        [tr("&File", "檔案(&F)"), tr("&Playback", "播放(&P)"), tr("&View", "檢視(&V)"), tr("&Options", "選項(&O)"), tr("&Help", "說明(&H)")]
    }

    pub unsafe fn menubar_rects(&self) -> Vec<RECT> {
        let l = self.layout();
        let dc = GetDC(self.hwnd);
        let old = SelectObject(dc, self.font as HGDIOBJ);
        let mut x = l.menubar.left + self.px(2);
        let mut v = Vec::new();
        for lab in Self::menu_labels() {
            let w = text_size(dc, lab, 0).0 + self.px(14);
            v.push(rc(x, l.menubar.top + self.px(1), x + w, l.menubar.bottom - self.px(1)));
            x += w;
        }
        SelectObject(dc, old);
        ReleaseDC(self.hwnd, dc);
        v
    }

    pub fn inv_panel(&self) {
        unsafe { InvalidateRect(self.panel, null(), 0) };
    }
    pub fn inv_status(&self) {
        if self.cfg.show_status && !self.fullscreen {
            let r = self.layout().status;
            unsafe { InvalidateRect(self.hwnd, &r, 0) };
        }
    }
    pub fn inv_all(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
            InvalidateRect(self.panel, null(), 0);
        }
    }

    pub fn lcd(&mut self, m: &str) {
        self.lcd_msg = Some((m.to_ascii_uppercase(), Instant::now()));
        self.inv_panel();
    }

    pub unsafe fn apply_layout(&mut self) {
        if self.hwnd.is_null() || self.panel.is_null() {
            return;
        }
        let l = self.layout();
        crate::audio::place(self.video, &l.video);
        let show_panel = if self.fullscreen { self.fs_panel } else { self.cfg.show_panel };
        if show_panel && !is_empty(&l.panel) {
            SetWindowPos(self.panel, HWND_TOP, l.panel.left, l.panel.top, rw(&l.panel), rh(&l.panel), SWP_SHOWWINDOW | SWP_NOACTIVATE);
        } else {
            ShowWindow(self.panel, SW_HIDE);
        }
        InvalidateRect(self.hwnd, null(), 0);
        self.inv_panel();
        if self.fullscreen || self.maximized() || self.playlist_inside {
            playlist::reposition();
        }
        crate::zoom::relayout();
    }

    // ------------------------------------------------------------ mpv

    unsafe fn init_mpv(&mut self) {
        let m = match Mpv::load() {
            Ok(m) => m,
            Err(e) => {
                self.load_error = Some(e);
                return;
            }
        };
        let c = &self.cfg;
        let wid = (self.video as isize).to_string();
        let watch = settings::data_dir().join("watch_later");
        let opts: Vec<(&str, String)> = vec![
            ("wid", wid),
            ("config", "no".into()),
            ("terminal", "no".into()),
            ("idle", "yes".into()),
            ("keep-open", "yes".into()),
            ("force-window", "no".into()),
            ("osc", "no".into()),
            ("osd-level", "0".into()),
            ("osd-bar", "no".into()),
            ("input-builtin-bindings", "no".into()),
            ("input-vo-keyboard", "no".into()),
            ("input-default-bindings", "yes".into()),
            ("drag-and-drop", "no".into()),
            ("load-stats-overlay", "no".into()),
            ("load-console", "no".into()),
            ("load-commands", "no".into()),
            ("load-select", "no".into()),
            ("load-positioning", "no".into()),
            ("load-context-menu", "no".into()),
            ("load-auto-profiles", "no".into()),
            ("cursor-autohide", "no".into()),
            ("keepaspect", "yes".into()),
            ("hwdec", if c.hwdec { "auto-safe" } else { "no" }.into()),
            ("deinterlace", if c.deinterlace { "yes" } else { "no" }.into()),
            ("af", if c.normalize { "dynaudnorm" } else { "" }.into()),
            ("volume", c.volume.to_string()),
            ("volume-max", "100".into()),
            ("sub-auto", if c.sub_auto { "fuzzy" } else { "no" }.into()),
            ("sub-font-size", c.sub_size.to_string()),
            ("slang", c.sub_lang.clone()),
            ("hr-seek", if c.precise_seek { "yes" } else { "default" }.into()),
            ("resume-playback", if c.resume { "yes" } else { "no" }.into()),
            ("watch-later-directory", watch.to_string_lossy().into_owned()),
            ("watch-later-options", "start".into()),
            ("audio-display", "no".into()),
            ("background", "color".into()), // not a checkerboard behind the transparent spectrum
            ("screenshot-jpeg-quality", "95".into()),
            ("demuxer-max-back-bytes", "20MiB".into()),
        ];
        for (k, v) in &opts {
            m.set_option(k, v);
        }
        if !m.initialize() {
            self.load_error = Some("mpv_initialize failed".into());
            return;
        }
        let obs: [(u64, &str, i32); 18] = [
            (pid::TIME, "time-pos", mpv::FMT_DOUBLE),
            (pid::DURATION, "duration", mpv::FMT_DOUBLE),
            (pid::PAUSE, "pause", mpv::FMT_FLAG),
            (pid::VOLUME, "volume", mpv::FMT_DOUBLE),
            (pid::MUTE, "mute", mpv::FMT_FLAG),
            (pid::IDLE, "idle-active", mpv::FMT_FLAG),
            (pid::EOF, "eof-reached", mpv::FMT_FLAG),
            (pid::WIDTH, "width", mpv::FMT_INT64),
            (pid::HEIGHT, "height", mpv::FMT_INT64),
            (pid::FPS, "container-fps", mpv::FMT_DOUBLE),
            (pid::SPEED, "speed", mpv::FMT_DOUBLE),
            (pid::VCODEC, "video-format", mpv::FMT_STRING),
            (pid::ACODEC, "audio-codec-name", mpv::FMT_STRING),
            (pid::TITLE, "media-title", mpv::FMT_STRING),
            (pid::ADELAY, "audio-delay", mpv::FMT_DOUBLE),
            (pid::SDELAY, "sub-delay", mpv::FMT_DOUBLE),
            (pid::DWIDTH, "dwidth", mpv::FMT_INT64),
            (pid::DHEIGHT, "dheight", mpv::FMT_INT64),
        ];
        for (i, n, f) in obs {
            m.observe(i, n, f);
        }
        for (key, cmd) in [
            ("MBTN_LEFT_DBL", "script-message away-dbl"),
            ("MBTN_LEFT", "script-message away-click"),
            ("MBTN_RIGHT", "script-message away-rclick"),
            ("WHEEL_UP", "script-message away-wheel 1"),
            ("WHEEL_DOWN", "script-message away-wheel -1"),
        ] {
            m.command(&["keybind", key, cmd]);
        }
        m.set_wakeup(wakeup, self.hwnd as *mut c_void);
        self.mpv = Some(m);
        if self.cfg.super_res {
            crate::sr::apply();
        }
    }

    pub fn m(&self) -> Option<&Mpv> {
        self.mpv.as_ref()
    }

    unsafe fn on_mpv(&mut self) {
        loop {
            let Some(ev) = self.mpv.as_ref().and_then(|m| m.poll()) else { break };
            match ev {
                mpv::Ev::Prop { id, val } => self.on_prop(id, val),
                mpv::Ev::FileLoaded => self.on_loaded(),
                mpv::Ev::EndFile { reason, error } => {
                    if reason == mpv::END_REASON_ERROR {
                        let _ = error;
                        self.lcd("ERROR");
                        self.loaded = false;
                        crate::audio::close();
                        let name = self.cur.and_then(|i| self.playlist.get(i)).map(|p| file_name(p)).unwrap_or_default();
                        dialog::msgbox(self.hwnd, "AwayMPEG Player", &format!("{}\n{}", tr("Cannot play this file:", "無法播放此檔案："), name));
                    }
                }
                mpv::Ev::ClientMessage(args) => {
                    match args.get(1).map(|s| s.as_str()) {
                        Some("away-dbl") => self.toggle_fullscreen(),
                        Some("away-click") => {
                            SetFocus(self.hwnd);
                        }
                        Some("away-rclick") => {
                            PostMessageW(self.hwnd, WM_CTXMENU, 0, 0);
                        }
                        Some("away-wheel") => {
                            let d: f64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0.0);
                            self.set_volume(self.volume + d * 5.0);
                        }
                        _ => {}
                    }
                }
                mpv::Ev::Shutdown => break,
                _ => {}
            }
        }
    }

    unsafe fn on_prop(&mut self, id: u64, v: PVal) {
        let f = |v: &PVal| match v {
            PVal::Double(d) => *d,
            PVal::Int(i) => *i as f64,
            _ => 0.0,
        };
        let b = |v: &PVal| matches!(v, PVal::Flag(true));
        let s = |v: &PVal| if let PVal::Str(s) = v { s.clone() } else { String::new() };
        // the spectrum of a sound file is not a video
        if self.audio.on() && matches!(id, pid::WIDTH | pid::HEIGHT | pid::DWIDTH | pid::DHEIGHT | pid::FPS | pid::VCODEC) {
            return;
        }
        match id {
            pid::TIME => {
                self.time = f(&v);
                let sec = self.time as i64;
                let thumb = panel::thumb_pos();
                if sec != self.last_sec || thumb != self.last_thumb {
                    self.last_sec = sec;
                    self.last_thumb = thumb;
                    self.inv_panel();
                }
            }
            pid::DURATION => {
                self.dur = f(&v);
                self.inv_panel();
            }
            pid::PAUSE => {
                self.paused = b(&v);
                self.inv_panel();
                self.inv_status();
            }
            pid::VOLUME => {
                self.volume = f(&v);
                if self.cfg.remember_volume {
                    self.cfg.volume = self.volume.round() as i32;
                }
                self.inv_panel();
                self.inv_status();
            }
            pid::MUTE => {
                self.muted = b(&v);
                self.inv_panel();
                self.inv_status();
            }
            pid::IDLE => {
                // (also sent once at startup, when a file may already be on its way)
                if b(&v) {
                    if self.loaded {
                        crate::audio::close();
                    }
                    self.loaded = false;
                    self.update_title();
                    self.inv_all();
                }
            }
            pid::EOF => {
                if b(&v) && self.loaded {
                    self.eof = true;
                    self.inv_panel();
                    self.on_eof();
                }
            }
            pid::WIDTH => self.vw = f(&v) as i64,
            pid::HEIGHT => {
                self.vh = f(&v) as i64;
                if self.cfg.super_res {
                    crate::sr::apply(); // the upscale factor follows the video height
                }
                self.inv_panel();
            }
            pid::DWIDTH => self.dw = f(&v) as i64,
            pid::DHEIGHT => self.dh = f(&v) as i64,
            pid::FPS => {
                self.fps = f(&v);
                self.inv_panel();
            }
            pid::SPEED => {
                self.speed = if f(&v) > 0.0 { f(&v) } else { 1.0 };
                self.inv_panel();
                self.inv_status();
            }
            pid::VCODEC => {
                self.vcodec = s(&v);
                self.inv_panel();
            }
            pid::ACODEC => {
                self.acodec = s(&v);
                self.inv_panel();
            }
            pid::TITLE => {
                self.media_title = s(&v);
                self.update_title();
            }
            pid::ADELAY => self.audio_delay = f(&v),
            pid::SDELAY => self.sub_delay = f(&v),
            _ => {}
        }
    }

    unsafe fn on_loaded(&mut self) {
        self.loaded = true;
        self.eof = false;
        self.stopped = false;
        self.last_sec = -1;
        crate::audio::read_tags();
        if let Some(p) = self.cur.and_then(|i| self.playlist.get(i)).cloned() {
            self.cfg.add_recent(&p);
            if !is_url(&p) {
                self.cfg.add_recent_dir(&parent_dir(&p));
            }
        }
        playlist::remember();
        self.update_title();
        playlist::refresh();
        self.inv_all();
    }

    unsafe fn on_eof(&mut self) {
        if !self.cfg.autoplay_next {
            return;
        }
        let Some(c) = self.cur else { return };
        if c + 1 < self.playlist.len() {
            self.play_index(c + 1);
        } else if self.cfg.repeat && !self.playlist.is_empty() {
            self.play_index(0);
        }
    }

    pub unsafe fn update_title(&mut self) {
        let t = if self.loaded {
            let name = self.cur.and_then(|i| self.playlist.get(i)).map(|p| file_name(p)).unwrap_or_else(|| self.media_title.clone());
            format!("AwayMPEG Player - {name}")
        } else {
            "AwayMPEG Player".to_string()
        };
        SetWindowTextW(self.hwnd, wz(&t).as_ptr());
        let l = self.layout();
        InvalidateRect(self.hwnd, &l.title, 0);
        self.inv_status();
    }

    pub fn title_text(&self) -> String {
        if self.loaded {
            let name = self.cur.and_then(|i| self.playlist.get(i)).map(|p| file_name(p)).unwrap_or_else(|| self.media_title.clone());
            format!("AwayMPEG Player - {name}")
        } else {
            "AwayMPEG Player".to_string()
        }
    }

    pub fn fmt_name(&self) -> String {
        let Some(p) = self.cur.and_then(|i| self.playlist.get(i)) else { return String::new() };
        if is_url(p) {
            return "URL".into();
        }
        match ext_of(p).as_str() {
            "mpg" | "mpeg" | "mpe" | "m1v" => "MPEG".into(),
            "m2v" => "MPEG2".into(),
            "dat" => "VCD".into(),
            "vob" => "DVD".into(),
            "" => String::new(),
            e => e.to_ascii_uppercase(),
        }
    }

    // ------------------------------------------------------------ playback commands

    pub unsafe fn load(&mut self, path: &str) {
        let Some(m) = self.mpv.as_ref() else {
            self.show_load_error();
            return;
        };
        if self.cfg.resume && self.loaded && !self.eof && self.time > 5.0 {
            m.cmd(&["write-watch-later-config"]);
        }
        let was = self.audio.on();
        let opts = crate::audio::prepare(path);
        if was || opts.is_some() {
            self.apply_layout();
        }
        let Some(m) = self.mpv.as_ref() else { return };
        match &opts {
            Some(o) => m.cmd(&["loadfile", path, "replace", "-1", o]),
            None => m.cmd(&["loadfile", path, "replace"]),
        }
        m.set_flag("pause", false);
        if (self.speed - 1.0).abs() > 0.001 {
            m.set_f64("speed", 1.0);
        }
        self.stopped = false;
        self.eof = false;
        self.time = 0.0;
        self.dur = 0.0;
        self.vw = 0;
        self.vh = 0;
        self.dw = 0;
        self.dh = 0;
        self.fps = 0.0;
        self.vcodec.clear();
        self.acodec.clear();
        if opts.is_some() && self.cfg.super_res {
            crate::sr::apply(); // no video upscaling for the spectrum
        }
        self.inv_panel();
    }

    pub unsafe fn play_index(&mut self, i: usize) {
        if i >= self.playlist.len() {
            return;
        }
        self.cur = Some(i);
        let p = self.playlist[i].clone();
        self.load(&p);
        playlist::refresh();
        self.update_title();
    }

    /// Open one or more paths: the first file starts immediately, the playlist is built afterwards.
    pub unsafe fn open_paths(&mut self, paths: Vec<String>) {
        let paths: Vec<String> = paths.into_iter().map(|p| p.trim().trim_matches('"').to_string()).filter(|p| !p.is_empty()).collect();
        if paths.is_empty() {
            return;
        }
        if paths.len() == 1 && !is_url(&paths[0]) && std::path::Path::new(&paths[0]).is_dir() {
            self.open_folder(&paths[0]);
            return;
        }
        let first = paths[0].clone();
        self.playlist = vec![first.clone()];
        self.cur = Some(0);
        self.load(&first);
        if !is_url(&first) {
            let dir = parent_dir(&first);
            if self.cfg.remember_folder {
                self.cfg.last_folder = dir.clone();
            }
            if paths.len() == 1 && self.cfg.folder_playlist {
                let list = scan_folder(&dir);
                if let Some(pos) = list.iter().position(|p| p.eq_ignore_ascii_case(&first)) {
                    self.playlist = list;
                    self.cur = Some(pos);
                }
            }
        }
        if paths.len() > 1 {
            self.playlist = paths;
            self.cur = Some(0);
        }
        playlist::refresh();
        self.update_title();
        self.inv_all();
    }

    pub unsafe fn open_folder(&mut self, dir: &str) {
        let list = scan_folder(dir);
        if list.is_empty() {
            dialog::msgbox(self.hwnd, "AwayMPEG Player", tr("No video or music files were found in this folder.", "此資料夾中找不到影片或音樂檔案。"));
            return;
        }
        if self.cfg.remember_folder {
            self.cfg.last_folder = dir.to_string();
        }
        self.playlist = list;
        self.play_index(0);
        playlist::refresh();
    }

    pub unsafe fn close_file(&mut self) {
        if let Some(m) = self.m() {
            if self.cfg.resume && self.loaded && !self.eof && self.time > 5.0 {
                m.cmd(&["write-watch-later-config"]);
            }
            m.cmd(&["stop"]);
        }
        self.loaded = false;
        self.stopped = false;
        self.time = 0.0;
        self.dur = 0.0;
        crate::audio::close();
        self.update_title();
        self.inv_all();
    }

    pub unsafe fn play(&mut self) {
        if !self.loaded {
            if !self.playlist.is_empty() {
                self.play_index(self.cur.unwrap_or(0));
            } else {
                dialogs::open_file();
            }
            return;
        }
        let Some(m) = self.mpv.as_ref() else { return };
        if self.eof {
            m.cmd(&["seek", "0", "absolute"]);
        }
        if (self.speed - 1.0).abs() > 0.001 {
            m.set_f64("speed", 1.0);
        }
        m.set_flag("pause", false);
        self.eof = false;
        self.stopped = false;
        self.lcd("\u{1} PLAY");
    }

    pub unsafe fn play_pause(&mut self) {
        if !self.loaded || self.paused || self.stopped || self.eof {
            self.play();
        } else {
            self.pause();
        }
    }

    pub unsafe fn pause(&mut self) {
        if !self.loaded {
            return;
        }
        let Some(m) = self.m() else { return };
        if self.stopped {
            self.play();
            return;
        }
        let np = !self.paused;
        m.set_flag("pause", np);
        self.lcd(if np { "\u{2} PAUSE" } else { "\u{1} PLAY" });
    }

    pub unsafe fn stop(&mut self) {
        if !self.loaded {
            return;
        }
        let Some(m) = self.m() else { return };
        m.set_flag("pause", true);
        m.cmd(&["seek", "0", "absolute", "exact"]);
        if (self.speed - 1.0).abs() > 0.001 {
            m.set_f64("speed", 1.0);
        }
        self.stopped = true;
        self.eof = false;
        self.lcd("\u{3} STOP");
        self.inv_all();
    }

    pub unsafe fn seek_rel(&mut self, d: f64) {
        if !self.loaded {
            return;
        }
        let Some(m) = self.m() else { return };
        let mode = if self.cfg.precise_seek { "relative+exact" } else { "relative+keyframes" };
        m.cmd(&["seek", &format!("{d}"), mode]);
        self.stopped = false;
        self.eof = false;
        let a = d.abs() as i64;
        let amt = if a >= 60 { format!("{}M", a / 60) } else { format!("{a}S") };
        self.lcd(&format!("{} {}{}", if d < 0.0 { "\u{5} REW" } else { "\u{4} FWD" }, if d < 0.0 { "-" } else { "+" }, amt));
    }

    pub unsafe fn seek_abs(&mut self, t: f64, exact: bool) {
        if !self.loaded {
            return;
        }
        let Some(m) = self.m() else { return };
        let mode = if exact && self.cfg.precise_seek { "absolute+exact" } else { "absolute+keyframes" };
        m.cmd(&["seek", &format!("{:.3}", t.max(0.0)), mode]);
        self.stopped = false;
        self.eof = false;
    }

    pub unsafe fn prev(&mut self) {
        match self.cur {
            Some(c) if self.loaded && self.time > 3.0 => {
                let _ = c;
                self.seek_abs(0.0, true);
            }
            Some(c) if c > 0 => self.play_index(c - 1),
            Some(_) => self.seek_abs(0.0, true),
            None => {}
        }
    }
    pub unsafe fn next(&mut self) {
        if let Some(c) = self.cur {
            if c + 1 < self.playlist.len() {
                self.play_index(c + 1);
            } else if self.cfg.repeat && !self.playlist.is_empty() {
                self.play_index(0);
            } else {
                self.lcd("END OF LIST");
            }
        }
    }

    pub unsafe fn set_speed(&mut self, sp: f64) {
        let Some(m) = self.m() else { return };
        m.set_f64("speed", sp);
        if self.loaded && (self.paused || self.stopped) {
            m.set_flag("pause", false);
            self.stopped = false;
        }
        self.lcd(&format!("SPEED X{}", fmt_speed(sp)));
    }

    pub unsafe fn set_volume(&mut self, v: f64) {
        let v = v.clamp(0.0, 100.0).round();
        if let Some(m) = self.m() {
            m.set_f64("volume", v);
            if self.muted && v > 0.0 {
                m.set_flag("mute", false);
            }
        }
        self.volume = v;
        self.lcd(&format!("VOL {:03}", v as i64));
    }

    pub unsafe fn toggle_mute(&mut self) {
        let nm = !self.muted;
        if let Some(m) = self.m() {
            m.set_flag("mute", nm);
        }
        self.muted = nm;
        self.lcd(if nm { "MUTE ON" } else { "MUTE OFF" });
    }

    pub unsafe fn set_aspect(&mut self, i: usize) {
        self.aspect = i;
        if let Some(m) = self.m() {
            m.set_str("keepaspect", if i == 4 { "no" } else { "yes" });
            m.set_str("video-aspect-override", ASPECTS[i].1);
        }
        self.lcd(&format!("ASPECT {}", ASPECTS[i].0));
    }

    pub unsafe fn add_delay(&mut self, audio: bool, d: f64) {
        let Some(m) = self.m() else { return };
        let prop = if audio { "audio-delay" } else { "sub-delay" };
        let cur = m.get_f64(prop).unwrap_or(0.0);
        let nv = if d == 0.0 { 0.0 } else { ((cur + d) * 1000.0).round() / 1000.0 };
        m.set_f64(prop, nv);
        if audio {
            self.audio_delay = nv;
        } else {
            self.sub_delay = nv;
        }
        self.lcd(&format!("{} {:+}MS", if audio { "A-DELAY" } else { "S-DELAY" }, (nv * 1000.0).round() as i64));
    }

    pub unsafe fn set_on_top(&mut self, b: bool) {
        self.cfg.on_top = b;
        if !self.fullscreen {
            SetWindowPos(self.hwnd, if b { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    pub unsafe fn toggle_fullscreen(&mut self) {
        if !self.fullscreen {
            self.fs_place = std::mem::zeroed();
            self.fs_place.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            GetWindowPlacement(self.hwnd, &mut self.fs_place);
            self.fs_style = GetWindowLongPtrW(self.hwnd, GWL_STYLE) as u32;
            let hm = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(hm, &mut mi);
            self.fullscreen = true;
            self.fs_panel = false;
            SetWindowLongPtrW(self.hwnd, GWL_STYLE, ((self.fs_style & !WS_OVERLAPPEDWINDOW) | WS_POPUP) as isize);
            let r = mi.rcMonitor;
            SetWindowPos(self.hwnd, HWND_TOP, r.left, r.top, rw(&r), rh(&r), SWP_FRAMECHANGED | SWP_NOOWNERZORDER);
            if let Some(m) = self.m() {
                m.set_str("cursor-autohide", "1500");
            }
        } else {
            self.fullscreen = false;
            SetWindowLongPtrW(self.hwnd, GWL_STYLE, self.fs_style as isize);
            SetWindowPlacement(self.hwnd, &self.fs_place);
            SetWindowPos(self.hwnd, if self.cfg.on_top { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED | SWP_NOOWNERZORDER);
            if let Some(m) = self.m() {
                m.set_str("cursor-autohide", "no");
            }
        }
        if !self.fullscreen && self.fs_auto_playlist {
            self.fs_auto_playlist = false;
            playlist::close(); // the edge-revealed playlist belongs to fullscreen only
        }
        self.apply_layout();
        playlist::reposition();
        self.inv_all();
    }

    pub unsafe fn size_video(&mut self, factor: f64) {
        if self.fullscreen {
            self.toggle_fullscreen();
        }
        if IsZoomed(self.hwnd) != 0 {
            ShowWindow(self.hwnd, SW_RESTORE);
        }
        // display aspect from dwidth/dheight, size from the decoded height
        // (dwidth/dheight are the filtered size, which super resolution enlarges)
        let (vw, vh) = if self.dw > 0 && self.dh > 0 && self.vh > 0 {
            ((self.vh as f64 * self.dw as f64 / self.dh as f64).round() as i64, self.vh)
        } else {
            (self.vw, self.vh)
        };
        if vw <= 0 || vh <= 0 {
            return;
        }
        let (cw, ch) = self.chrome_size();
        let mut w = (vw as f64 * factor).round() as i32 + cw;
        let mut h = (vh as f64 * factor).round() as i32 + ch;
        let hm = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(hm, &mut mi);
        let work = mi.rcWork;
        w = w.min(rw(&work));
        h = h.min(rh(&work));
        let mut wr = empty();
        GetWindowRect(self.hwnd, &mut wr);
        let x = wr.left.clamp(work.left, work.right - w);
        let y = wr.top.clamp(work.top, work.bottom - h);
        SetWindowPos(self.hwnd, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        self.lcd(&format!("SIZE {}%", (factor * 100.0) as i32));
    }

    pub unsafe fn set_lang(&mut self, zh: bool) {
        self.cfg.lang_zh = zh;
        i18n::set_zh(zh);
        self.make_fonts();
        self.apply_layout();
        self.inv_all();
        playlist::rebuild();
    }

    /// Switch the skin of every window that is open.
    pub unsafe fn set_skin(&mut self, s: Skin) {
        self.cfg.skin = s;
        skin::set(s);
        self.make_fonts();
        skin::corners(self.hwnd);
        skin::corners(self.tip);
        // the blue control panel needs a little more room than a tiny classic window has
        let mut wr = empty();
        GetWindowRect(self.hwnd, &mut wr);
        let min = self.min_width();
        if rw(&wr) < min && !self.fullscreen && IsIconic(self.hwnd) == 0 {
            SetWindowPos(self.hwnd, null_mut(), 0, 0, min, rh(&wr), SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.apply_layout();
        self.inv_all();
        crate::audio::reskin();
        playlist::rebuild();
    }
    fn min_width(&self) -> i32 {
        self.px(skin::pick(440, 500))
    }

    pub unsafe fn show_load_error(&self) {
        let e = self.load_error.clone().unwrap_or_default();
        dialog::msgbox(
            self.hwnd,
            "AwayMPEG Player",
            &format!("{}\n{}", tr("The playback engine could not be loaded.", "無法載入播放核心。"), e),
        );
    }

    pub fn tracks(&self, kind: &str) -> Vec<(i64, String, bool)> {
        let Some(m) = self.m() else { return vec![] };
        let n = m.get_i64("track-list/count").unwrap_or(0);
        let mut v = Vec::new();
        for i in 0..n {
            let p = |f: &str| format!("track-list/{i}/{f}");
            if m.get_str(&p("type")).as_deref() != Some(kind) {
                continue;
            }
            let tid = m.get_i64(&p("id")).unwrap_or(0);
            let mut label = format!("#{tid}");
            if let Some(t) = m.get_str(&p("title")) {
                label.push_str(&format!("  {t}"));
            }
            if let Some(l) = m.get_str(&p("lang")) {
                label.push_str(&format!("  [{l}]"));
            }
            if let Some(c) = m.get_str(&p("codec")) {
                label.push_str(&format!("  ({c})"));
            }
            if m.get_flag(&p("external")) == Some(true) {
                label.push_str(tr("  external", "  外部"));
            }
            let sel = m.get_flag(&p("selected")).unwrap_or(false);
            v.push((tid, label.replace('&', "&&"), sel));
        }
        v
    }

    // ------------------------------------------------------------ menus

    pub fn build_menu(&self, i: usize) -> Vec<MItem> {
        let c = &self.cfg;
        let has = self.loaded;
        match i {
            0 => {
                let mut recent: Vec<MItem> = c
                    .recent
                    .iter()
                    .enumerate()
                    .map(|(n, p)| {
                        let shown = if p.chars().count() > 60 { format!("...{}", p.chars().rev().take(57).collect::<Vec<_>>().into_iter().rev().collect::<String>()) } else { p.clone() };
                        MItem::cmd(&format!("&{} {}", (n + 1) % 10, shown.replace('&', "&&")), "", id::RECENT0 + n as u32)
                    })
                    .collect();
                if !recent.is_empty() {
                    recent.push(MItem::Sep);
                    recent.push(MItem::cmd(tr("&Clear List", "清除清單(&C)"), "", id::RECENT_CLEAR));
                }
                let mut v = vec![
                    MItem::cmd(tr("&Open File...", "開啟檔案(&O)..."), "Ctrl+O", id::OPEN),
                    MItem::cmd(tr("Open &Folder...", "開啟資料夾(&F)..."), "Ctrl+Shift+O", id::OPEN_FOLDER),
                    MItem::cmd(tr("Open &URL...", "開啟網址(&U)..."), "Ctrl+U", id::OPEN_URL),
                ];
                if c.show_recent {
                    v.push(MItem::sub(tr("&Recent Files", "最近開啟的檔案(&R)"), recent));
                }
                v.extend([
                    MItem::Sep,
                    MItem::cmd(tr("&Close File", "關閉檔案(&C)"), "Ctrl+W", id::CLOSE).enabled(has),
                    MItem::Sep,
                    MItem::cmd(tr("E&xit", "結束(&X)"), "Alt+F4", id::EXIT),
                ]);
                v
            }
            1 => {
                let seek_lbl = [
                    (tr("Seek Backward 5s", "倒退 5 秒"), "←"),
                    (tr("Seek Forward 5s", "快進 5 秒"), "→"),
                    (tr("Seek Backward 30s", "倒退 30 秒"), "Ctrl+←, 1"),
                    (tr("Seek Forward 30s", "快進 30 秒"), "Ctrl+→, 7"),
                    (tr("Seek Backward 1m", "倒退 1 分鐘"), "Alt+←, 2"),
                    (tr("Seek Forward 1m", "快進 1 分鐘"), "Alt+→, 8"),
                    (tr("Seek Backward 10m", "倒退 10 分鐘"), "Ctrl+Alt+←, 3"),
                    (tr("Seek Forward 10m", "快進 10 分鐘"), "Ctrl+Alt+→, 9"),
                ];
                let speeds = SPEEDS
                    .iter()
                    .enumerate()
                    .map(|(n, s)| MItem::cmd(&format!("{}x", fmt_speed(*s)), "", id::SPEED0 + n as u32).radio((self.speed - s).abs() < 0.01))
                    .collect();
                let mut v = vec![
                    MItem::cmd(tr("&Play / Pause", "播放 / 暫停(&P)"), "Space", id::PLAYPAUSE),
                    MItem::cmd(tr("&Stop", "停止(&S)"), "S", id::STOP).enabled(has),
                    MItem::Sep,
                ];
                for (n, (t, k)) in seek_lbl.iter().enumerate() {
                    v.push(MItem::cmd(t, k, id::SEEK0 + n as u32).enabled(has));
                    if n % 2 == 1 && n < 7 {
                        v.push(MItem::Sep);
                    }
                }
                v.extend([
                    MItem::Sep,
                    MItem::cmd(tr("Pre&vious", "上一個(&V)"), "PgUp", id::PREV).enabled(self.cur.is_some()),
                    MItem::cmd(tr("&Next", "下一個(&N)"), "PgDn", id::NEXT).enabled(self.cur.map(|c| c + 1 < self.playlist.len()).unwrap_or(false) || c.repeat),
                    MItem::sub(tr("Spee&d", "播放速度(&D)"), speeds),
                    MItem::cmd(tr("&Repeat Playlist", "重複播放清單(&R)"), "", id::REPEAT).check(c.repeat),
                ]);
                v
            }
            2 => {
                let aspects = ASPECTS
                    .iter()
                    .enumerate()
                    .map(|(n, (l, _))| {
                        let label = match n {
                            0 => tr("&Auto", "自動(&A)").to_string(),
                            4 => tr("&Stretch", "延展(&S)").to_string(),
                            _ => l.to_string(),
                        };
                        MItem::cmd(&label, "", id::ASPECT0 + n as u32).radio(self.aspect == n)
                    })
                    .collect();
                vec![
                    MItem::cmd(tr("&Half Size (50%)", "一半大小 (50%)(&H)"), "Alt+1", id::SIZE50).enabled(has && self.vw > 0),
                    MItem::cmd(tr("&Normal Size (100%)", "原始大小 (100%)(&N)"), "Alt+2", id::SIZE100).enabled(has && self.vw > 0),
                    MItem::cmd(tr("&Double Size (200%)", "兩倍大小 (200%)(&D)"), "Alt+3", id::SIZE200).enabled(has && self.vw > 0),
                    MItem::cmd(tr("&Fullscreen", "全螢幕(&F)"), "Alt+Enter", id::FULLSCREEN).check(self.fullscreen),
                    MItem::sub(tr("&Aspect Ratio", "長寬比(&A)"), aspects),
                    MItem::Sep,
                    MItem::cmd(tr("Always on &Top", "永遠在最上層(&T)"), "Ctrl+T", id::ONTOP).check(c.on_top),
                    MItem::cmd(tr("&Control Panel", "控制面板(&C)"), "Ctrl+1", id::PANEL).check(c.show_panel),
                    MItem::cmd(tr("&Status Bar", "狀態列(&S)"), "Ctrl+2", id::STATUS).check(c.show_status),
                    MItem::Sep,
                    MItem::cmd(tr("&Playlist", "播放清單(&P)"), "L", id::PLAYLIST).check(playlist::is_open() && !self.edit_mode),
                    MItem::cmd(tr("Media &Information...", "媒體資訊(&I)..."), "Ctrl+I", id::INFO).enabled(has),
                ]
            }
            3 => {
                let at: Vec<MItem> = self.tracks("audio").into_iter().map(|(t, l, s)| MItem::cmd(&l, "", id::AUDIO_TRACK0 + t as u32).radio(s)).collect();
                let mut st: Vec<MItem> = vec![];
                let subs = self.tracks("sub");
                if has {
                    st.push(MItem::cmd(tr("&Off", "關閉(&O)"), "", id::SUB_OFF).radio(!subs.iter().any(|s| s.2)));
                    if !subs.is_empty() {
                        st.push(MItem::Sep);
                    }
                }
                st.extend(subs.into_iter().map(|(t, l, s)| MItem::cmd(&l, "", id::SUB_TRACK0 + t as u32).radio(s)));
                let vol = vec![
                    MItem::cmd(tr("Volume &Up", "增加音量(&U)"), "↑", id::VOL_UP),
                    MItem::cmd(tr("Volume &Down", "降低音量(&D)"), "↓", id::VOL_DOWN),
                    MItem::Sep,
                    MItem::cmd("0%", "", id::VOL_SET0).radio(self.volume.round() as i32 == 0),
                    MItem::cmd("25%", "", id::VOL_SET0 + 1).radio(self.volume.round() as i32 == 25),
                    MItem::cmd("50%", "", id::VOL_SET0 + 2).radio(self.volume.round() as i32 == 50),
                    MItem::cmd("75%", "", id::VOL_SET0 + 3).radio(self.volume.round() as i32 == 75),
                    MItem::cmd("100%", "", id::VOL_SET0 + 4).radio(self.volume.round() as i32 == 100),
                ];
                let delay_items = |cur: f64, m: u32, p: u32, z: u32, km: &str, kp: &str| {
                    vec![
                        MItem::Label(format!("{} {:+} ms", tr("Current:", "目前："), (cur * 1000.0).round() as i64)),
                        MItem::Sep,
                        MItem::cmd(tr("&Decrease 100 ms", "減少 100 毫秒(&D)"), km, m),
                        MItem::cmd(tr("&Increase 100 ms", "增加 100 毫秒(&I)"), kp, p),
                        MItem::cmd(tr("&Reset", "重設(&R)"), "", z),
                    ]
                };
                vec![
                    MItem::sub(
                        "語言 / &Language",
                        vec![MItem::cmd("中文 (繁體)", "", id::LANG_ZH).radio(c.lang_zh), MItem::cmd("English", "", id::LANG_EN).radio(!c.lang_zh)],
                    ),
                    MItem::sub(
                        tr("S&kin", "外觀(&K)"),
                        vec![
                            MItem::cmd(tr("Classic Windows 95", "經典 Windows 95"), "", id::SKIN_CLASSIC).radio(c.skin == Skin::Classic),
                            MItem::cmd(tr("Light Blue", "淺藍"), "", id::SKIN_BLUE).radio(c.skin == Skin::Blue),
                        ],
                    ),
                    MItem::Sep,
                    MItem::sub(tr("&Audio Track", "音軌(&A)"), at),
                    MItem::sub(tr("&Subtitle Track", "字幕(&S)"), st),
                    MItem::cmd(tr("Load Su&btitle...", "載入外部字幕(&B)..."), "", id::LOAD_SUB).enabled(has),
                    MItem::Sep,
                    MItem::sub(tr("&Volume", "音量(&V)"), vol),
                    MItem::cmd(tr("&Mute", "靜音(&M)"), "M", id::MUTE).check(self.muted),
                    MItem::sub(tr("Audio &Delay", "音訊同步(&D)"), delay_items(self.audio_delay, id::ADELAY_M, id::ADELAY_P, id::ADELAY_0, "Ctrl+-", "Ctrl+=")),
                    MItem::sub(tr("Subti&tle Delay", "字幕同步(&T)"), delay_items(self.sub_delay, id::SDELAY_M, id::SDELAY_P, id::SDELAY_0, "Z", "X")),
                    MItem::Sep,
                    MItem::cmd(tr("Video S&ettings...", "影像設定(&E)..."), "Ctrl+E", id::VIDEO_SETTINGS),
                    MItem::cmd(tr("&Preferences...", "偏好設定(&P)..."), "Ctrl+P", id::PREFS),
                ]
            }
            _ => vec![
                MItem::cmd(tr("&Check for Updates...", "檢查更新(&C)..."), "", id::CHECK_UPDATE),
                MItem::cmd(tr("AwayMPEG Player on &GitHub", "GitHub 專案頁面(&G)"), "", id::HOMEPAGE),
                MItem::Sep,
                MItem::cmd(tr("&About AwayMPEG Player...", "關於 AwayMPEG Player(&A)..."), "F1", id::ABOUT),
            ],
        }
    }

    pub unsafe fn command(&mut self, cmd: u32) {
        match cmd {
            id::OPEN => dialogs::open_file(),
            id::OPEN_FOLDER => dialogs::open_folder(),
            id::OPEN_URL => dialogs::open_url(),
            id::CLOSE => self.close_file(),
            id::EXIT => {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            }
            id::RECENT_CLEAR => self.cfg.recent.clear(),
            c if (id::RECENT0..id::RECENT0 + 10).contains(&c) => {
                if let Some(p) = self.cfg.recent.get((c - id::RECENT0) as usize).cloned() {
                    self.open_paths(vec![p]);
                }
            }
            id::PLAYPAUSE => self.play_pause(),
            id::STOP => self.stop(),
            c if (id::SEEK0..id::SEEK0 + 8).contains(&c) => self.seek_rel(SEEKS[(c - id::SEEK0) as usize]),
            id::PREV => self.prev(),
            id::NEXT => self.next(),
            id::REPEAT => {
                self.cfg.repeat = !self.cfg.repeat;
                self.lcd(if self.cfg.repeat { "REPEAT ON" } else { "REPEAT OFF" });
            }
            c if (id::SPEED0..id::SPEED0 + SPEEDS.len() as u32).contains(&c) => self.set_speed(SPEEDS[(c - id::SPEED0) as usize]),
            id::SIZE50 => self.size_video(0.5),
            id::SIZE100 => self.size_video(1.0),
            id::SIZE200 => self.size_video(2.0),
            id::FULLSCREEN => self.toggle_fullscreen(),
            c if (id::ASPECT0..id::ASPECT0 + 5).contains(&c) => self.set_aspect((c - id::ASPECT0) as usize),
            id::ONTOP => self.set_on_top(!self.cfg.on_top),
            id::PANEL => {
                self.cfg.show_panel = !self.cfg.show_panel;
                self.apply_layout();
            }
            id::STATUS => {
                self.cfg.show_status = !self.cfg.show_status;
                self.apply_layout();
            }
            id::PLAYLIST => playlist::toggle(),
            id::INFO => dialogs::media_info(),
            id::LANG_ZH => self.set_lang(true),
            id::LANG_EN => self.set_lang(false),
            id::SKIN_CLASSIC => self.set_skin(Skin::Classic),
            id::SKIN_BLUE => self.set_skin(Skin::Blue),
            id::LOAD_SUB => dialogs::load_subtitle(),
            id::VOL_UP => self.set_volume(self.volume + 5.0),
            id::VOL_DOWN => self.set_volume(self.volume - 5.0),
            c if (id::VOL_SET0..id::VOL_SET0 + 5).contains(&c) => self.set_volume(((c - id::VOL_SET0) * 25) as f64),
            id::MUTE => self.toggle_mute(),
            id::ADELAY_M => self.add_delay(true, -0.1),
            id::ADELAY_P => self.add_delay(true, 0.1),
            id::ADELAY_0 => self.add_delay(true, 0.0),
            id::SDELAY_M => self.add_delay(false, -0.1),
            id::SDELAY_P => self.add_delay(false, 0.1),
            id::SDELAY_0 => self.add_delay(false, 0.0),
            id::VIDEO_SETTINGS => dialogs::video_settings(),
            id::PREFS => dialogs::preferences(),
            id::ABOUT => dialogs::about(),
            id::CHECK_UPDATE => crate::update::check(true),
            id::HOMEPAGE => crate::update::open_url(crate::update::REPO_URL),
            id::SUB_OFF => {
                if let Some(m) = self.m() {
                    m.set_str("sid", "no");
                }
                self.lcd("SUBTITLE OFF");
            }
            id::TRAY_RESTORE => self.restore_from_tray(),
            c if (id::AUDIO_TRACK0..id::AUDIO_TRACK0 + 100).contains(&c) => {
                if let Some(m) = self.m() {
                    m.set_str("aid", &(c - id::AUDIO_TRACK0).to_string());
                }
                self.lcd(&format!("AUDIO #{}", c - id::AUDIO_TRACK0));
            }
            c if (id::SUB_TRACK0..id::SUB_TRACK0 + 100).contains(&c) => {
                if let Some(m) = self.m() {
                    m.set_str("sid", &(c - id::SUB_TRACK0).to_string());
                }
                self.lcd(&format!("SUBTITLE #{}", c - id::SUB_TRACK0));
            }
            _ => {}
        }
        self.inv_all();
    }

    // ------------------------------------------------------------ tray

    unsafe fn tray_data(&self) -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = self.icon_small;
        let tip = ws(&self.title_text());
        let n = tip.len().min(127);
        nid.szTip[..n].copy_from_slice(&tip[..n]);
        nid
    }
    unsafe fn to_tray(&mut self) {
        let nid = self.tray_data();
        Shell_NotifyIconW(NIM_ADD, &nid);
        ShowWindow(self.hwnd, SW_HIDE);
        self.in_tray = true;
    }
    pub unsafe fn restore_from_tray(&mut self) {
        if self.in_tray {
            let nid = self.tray_data();
            Shell_NotifyIconW(NIM_DELETE, &nid);
            self.in_tray = false;
        }
        ShowWindow(self.hwnd, SW_SHOW);
        if IsIconic(self.hwnd) != 0 {
            ShowWindow(self.hwnd, SW_RESTORE);
        }
        SetForegroundWindow(self.hwnd);
    }

    // ------------------------------------------------------------ painting

    unsafe fn paint(&mut self, hdc: HDC) {
        let mut c = empty();
        GetClientRect(self.hwnd, &mut c);
        let b = begin_buf(hdc, c.right, c.bottom);
        let dc = b.dc;
        let k = self.k;
        let l = self.layout();
        if skin::blue() && !self.fullscreen {
            self.paint_blue(dc, &c, &l);
            b.finish();
            return;
        }
        fill(dc, &c, if self.fullscreen { BLACK } else { FACE });
        if !self.fullscreen {
            if l.frame > 0 {
                window_frame(dc, &c, k);
            }
            // caption
            let btns = self.caption_buttons(&l.title);
            let glyphs: [&[&str]; 3] = [icons::CAP_MIN, if self.maximized() { icons::CAP_RESTORE } else { icons::CAP_MAX }, icons::CAP_CLOSE];
            let list: Vec<(RECT, &[&str], bool)> = (0..3).map(|i| (btns[i], glyphs[i], self.cap_down == Some(i) && self.cap_inside)).collect();
            caption(dc, &l.title, &self.title_text(), self.active, &list, k, self.font_bold, true);
            // menu bar
            let old = SelectObject(dc, self.font as HGDIOBJ);
            let rects = self.menubar_rects();
            for (i, lab) in Self::menu_labels().iter().enumerate() {
                let r = rects[i];
                let open = self.menu_open == Some(i);
                if open {
                    thin_sunken(dc, &r, k);
                }
                let tr_ = if open { offset(&r, k, k) } else { r };
                text(dc, lab, &tr_, DT_CENTER | DT_VCENTER | DT_SINGLELINE, BLACK);
            }
            // video border
            sunken(dc, &l.video_outer, k);
            // status bar
            if !is_empty(&l.status) {
                self.paint_status(dc, &l.status);
            }
            SelectObject(dc, old);
        }
        b.finish();
    }

    unsafe fn paint_blue(&self, dc: HDC, c: &RECT, l: &Layout) {
        let k = self.k;
        fill(dc, c, skin::BAR);
        if l.frame > 0 {
            ring(dc, c, skin::EDGE, skin::EDGE, k);
        }
        let btns = self.caption_buttons(&l.title);
        let max = if self.maximized() { skin::ico::WIN_RESTORE } else { skin::ico::WIN_MAX };
        let svgs = [skin::ico::WIN_MIN, max, skin::ico::WIN_CLOSE];
        let list: Vec<(RECT, &str, bool, bool, bool)> =
            (0..3).map(|i| (btns[i], svgs[i], self.cap_down == Some(i) && self.cap_inside, self.cap_hot == Some(i), false)).collect();
        skin::caption(dc, &l.title, &self.title_text(), self.active, &list, self.font_bold, Some(self.px(18)), self.px(6));
        let old = SelectObject(dc, self.font as HGDIOBJ);
        for (i, (r, lab)) in self.menubar_rects().iter().zip(Self::menu_labels()).enumerate() {
            if self.menu_open == Some(i) || self.menu_hot == Some(i) {
                skin::round(dc, r, self.px(5), Some(if self.menu_open == Some(i) { skin::DOWN } else { skin::HOVER }), None);
            }
            text(dc, lab, r, DT_CENTER | DT_VCENTER | DT_SINGLELINE, skin::TEXT);
        }
        ring(dc, &l.video_outer, skin::PANE_EDGE, skin::PANE_EDGE, k);
        fill(dc, &l.video, BLACK);
        if !is_empty(&l.status) {
            self.paint_status(dc, &l.status);
        }
        SelectObject(dc, old);
    }

    /// Blue skin: highlight the caption button / menu title under the mouse (UI timer).
    unsafe fn hover_tick(&mut self, cur: POINT) {
        if !skin::blue() || self.fullscreen {
            return;
        }
        let mut p = cur;
        ScreenToClient(self.hwnd, &mut p);
        let here = self.modal == 0 && WindowFromPoint(cur) == self.hwnd;
        let l = self.layout();
        let cap = self.caption_buttons(&l.title).iter().position(|r| here && pt_in(r, p.x, p.y));
        let menu = if here && pt_in(&l.menubar, p.x, p.y) { self.menubar_rects().iter().position(|r| pt_in(r, p.x, p.y)) } else { None };
        if cap != self.cap_hot {
            self.cap_hot = cap;
            InvalidateRect(self.hwnd, &l.title, 0);
        }
        if menu != self.menu_hot {
            self.menu_hot = menu;
            InvalidateRect(self.hwnd, &l.menubar, 0);
        }
    }

    unsafe fn paint_status(&self, dc: HDC, sb: &RECT) {
        let k = self.k;
        let blue = skin::blue();
        fill(dc, sb, skin::pick(FACE, skin::BAR));
        let top = sb.top + self.px(2);
        let grip = if self.maximized() { 0 } else { self.px(14) };
        let gap = self.px(2);
        let mut right = sb.right - grip;
        let vol_text = if self.muted {
            tr("Mute", "靜音").to_string()
        } else {
            format!("{} {}%", tr("Vol", "音量"), self.volume.round() as i64)
        };
        let pos_text = match self.cur {
            Some(c) if !self.playlist.is_empty() => format!("{} / {}", c + 1, self.playlist.len()),
            _ => String::new(),
        };
        let speed_text = format!("{}x", fmt_speed(self.speed));
        let segs = [(vol_text, self.px(74)), (speed_text, self.px(48)), (pos_text, self.px(64))];
        let mut rects = Vec::new();
        for (t, w) in segs.iter() {
            let r = rc(right - w, top, right, sb.bottom);
            rects.push((r, t.clone()));
            right = r.left - gap;
        }
        let state = if !self.loaded {
            tr("Ready", "就緒").to_string()
        } else {
            let st = if self.stopped {
                tr("Stopped", "停止")
            } else if self.eof {
                tr("Finished", "播放完畢")
            } else if self.paused {
                tr("Paused", "暫停")
            } else {
                tr("Playing", "播放中")
            };
            let name = self.cur.and_then(|i| self.playlist.get(i)).map(|p| file_name(p)).unwrap_or_default();
            format!("{st}: {name}")
        };
        rects.push((rc(sb.left, top, right, sb.bottom), state));
        for (r, t) in rects {
            if !blue {
                thin_sunken(dc, &r, k);
            }
            text(dc, &t, &rc(r.left + self.px(4), r.top, r.right - self.px(2), r.bottom), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX, skin::pick(BLACK, skin::DIM));
        }
        if grip > 0 && !blue {
            // classic striped size grip
            let n = 12;
            let gk = k;
            let gx = sb.right - n * gk - k;
            let gy = sb.bottom - n * gk - k;
            for y in 0..n {
                for x in 0..n {
                    let d = x + y;
                    if d >= n - 1 {
                        let c = match (d - (n - 1)) % 4 {
                            0 => Some(HILITE),
                            1 | 2 => Some(SHADOW),
                            _ => None,
                        };
                        if let Some(c) = c {
                            fillr(dc, gx + x * gk, gy + y * gk, gx + (x + 1) * gk, gy + (y + 1) * gk, c);
                        }
                    }
                }
            }
        }
    }

    unsafe fn hit_test(&self, sx: i32, sy: i32) -> u32 {
        let mut p = POINT { x: sx, y: sy };
        ScreenToClient(self.hwnd, &mut p);
        if self.fullscreen {
            return HTCLIENT;
        }
        let mut c = empty();
        GetClientRect(self.hwnd, &mut c);
        let l = self.layout();
        if !self.maximized() {
            let f = l.frame.max(self.px(4));
            let corner = self.px(16);
            let left = p.x < f;
            let right = p.x >= c.right - f;
            let top = p.y < f;
            let bottom = p.y >= c.bottom - f;
            let near_l = p.x < corner;
            let near_r = p.x >= c.right - corner;
            let near_t = p.y < corner;
            let near_b = p.y >= c.bottom - corner;
            if top && near_l || left && near_t {
                return HTTOPLEFT;
            }
            if top && near_r || right && near_t {
                return HTTOPRIGHT;
            }
            if bottom && near_l || left && near_b {
                return HTBOTTOMLEFT;
            }
            if bottom && near_r || right && near_b {
                return HTBOTTOMRIGHT;
            }
            if left {
                return HTLEFT;
            }
            if right {
                return HTRIGHT;
            }
            if top {
                return HTTOP;
            }
            if bottom {
                return HTBOTTOM;
            }
            if !is_empty(&l.status) {
                let g = self.px(16);
                if p.x >= l.status.right - g && p.y >= l.status.bottom - g {
                    return HTBOTTOMRIGHT;
                }
            }
        }
        if pt_in(&l.title, p.x, p.y) {
            let btns = self.caption_buttons(&l.title);
            if btns.iter().any(|b| pt_in(b, p.x, p.y)) {
                return HTCLIENT;
            }
            return HTCAPTION;
        }
        HTCLIENT
    }

    pub unsafe fn show_context_menu(&mut self) {
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(self.hwnd);
        let labels = Self::menu_labels();
        let hwnd = self.hwnd;
        let build = |_: usize| -> Vec<MItem> {
            let a = app();
            let mut v = vec![
                MItem::cmd(tr("&Play / Pause", "播放 / 暫停(&P)"), "Space", id::PLAYPAUSE),
                MItem::cmd(tr("&Stop", "停止(&S)"), "S", id::STOP).enabled(a.loaded),
                MItem::cmd(tr("&Fullscreen", "全螢幕(&F)"), "Alt+Enter", id::FULLSCREEN).check(a.fullscreen),
                MItem::Sep,
            ];
            for (i, l) in labels.iter().enumerate() {
                v.push(MItem::sub(l, a.build_menu(i)));
            }
            v
        };
        if let Some(c) = menu::run(hwnd, None, Some(pt), &build, &|_| {}) {
            app().command(c);
        }
    }

    pub unsafe fn open_menubar(&mut self, i: usize, kb: bool) {
        if self.fullscreen {
            return;
        }
        let mut rects = self.menubar_rects();
        for r in rects.iter_mut() {
            let mut p1 = POINT { x: r.left, y: r.top };
            let mut p2 = POINT { x: r.right, y: r.bottom };
            ClientToScreen(self.hwnd, &mut p1);
            ClientToScreen(self.hwnd, &mut p2);
            *r = rc(p1.x, p1.y, p2.x, p2.y);
        }
        let hwnd = self.hwnd;
        let res = menu::run(
            hwnd,
            Some((i, rects, kb)),
            None,
            &|j| app().build_menu(j),
            &|o| {
                let a = app();
                a.menu_open = o;
                let l = a.layout();
                InvalidateRect(a.hwnd, &l.menubar, 0);
                UpdateWindow(a.hwnd);
            },
        );
        if let Some(c) = res {
            app().command(c);
        }
    }

    unsafe fn on_key(&mut self, vk: u16, sys: bool) -> bool {
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
        let alt = sys || GetKeyState(VK_MENU as i32) < 0;
        let shift = GetKeyState(VK_SHIFT as i32) < 0;
        match vk {
            VK_LEFT | VK_RIGHT => {
                let fwd = vk == VK_RIGHT;
                let amt = if ctrl && alt { 600.0 } else if alt { 60.0 } else if ctrl { 30.0 } else { 5.0 };
                self.seek_rel(if fwd { amt } else { -amt });
            }
            0x37 | VK_NUMPAD7 if !alt && !ctrl => self.seek_rel(30.0),
            0x38 | VK_NUMPAD8 if !alt && !ctrl => self.seek_rel(60.0),
            0x39 | VK_NUMPAD9 if !alt && !ctrl => self.seek_rel(600.0),
            // edit mode: 1-6 (top row or keypad) records the file for that category
            0x31..=0x36 if !alt && !ctrl && playlist::edit_open() => playlist::assign((vk - 0x30) as u8),
            VK_NUMPAD1..=VK_NUMPAD6 if !alt && !ctrl && playlist::edit_open() => playlist::assign((vk - VK_NUMPAD0) as u8),
            // 1 / 2 / 3 rewind 30 s / 1 min / 10 min (mirror of 7 / 8 / 9)
            0x31 | VK_NUMPAD1 if !alt && !ctrl => self.seek_rel(-30.0),
            0x32 | VK_NUMPAD2 if !alt && !ctrl => self.seek_rel(-60.0),
            0x33 | VK_NUMPAD3 if !alt && !ctrl => self.seek_rel(-600.0),
            0x31 if alt => self.size_video(0.5),
            0x32 if alt => self.size_video(1.0),
            0x33 if alt => self.size_video(2.0),
            0x31 if ctrl => self.command(id::PANEL),
            0x32 if ctrl => self.command(id::STATUS),
            VK_SPACE if !alt => self.play_pause(),
            VK_MEDIA_PLAY_PAUSE => self.play_pause(),
            VK_MEDIA_STOP => self.stop(),
            VK_MEDIA_NEXT_TRACK | VK_NEXT => self.next(),
            VK_MEDIA_PREV_TRACK | VK_PRIOR => self.prev(),
            // edit mode: Up/Down switch to the previous/next file of the shown list
            VK_UP if !alt && playlist::edit_open() => playlist::step(-1),
            VK_DOWN if !alt && playlist::edit_open() => playlist::step(1),
            // playlist shown (any window mode): Up/Down switch to the previous/next entry,
            // the same as inside the list, whichever window has the keyboard focus
            VK_UP if !alt && !self.playlist_wnd.is_null() => {
                if let Some(c) = self.cur {
                    if c > 0 {
                        self.play_index(c - 1);
                    }
                }
            }
            VK_DOWN if !alt && !self.playlist_wnd.is_null() => {
                if let Some(c) = self.cur {
                    if c + 1 < self.playlist.len() {
                        self.play_index(c + 1);
                    }
                }
            }
            VK_UP if !alt => self.set_volume(self.volume + 5.0),
            VK_DOWN if !alt => self.set_volume(self.volume - 5.0),
            VK_VOLUME_MUTE => self.toggle_mute(),
            VK_RETURN if crate::zoom::selecting() => crate::zoom::apply(),
            VK_RETURN => self.toggle_fullscreen(),
            VK_F11 => self.toggle_fullscreen(),
            VK_ESCAPE => {
                if crate::zoom::selecting() {
                    crate::zoom::cancel();
                } else if self.fullscreen {
                    self.toggle_fullscreen();
                }
            }
            VK_F1 => dialogs::about(),
            0x4F if ctrl && shift => dialogs::open_folder(),        // Ctrl+Shift+O
            0x4F if ctrl => dialogs::open_file(),                   // Ctrl+O
            0x55 if ctrl => dialogs::open_url(),                    // Ctrl+U
            0x57 if ctrl => self.close_file(),                      // Ctrl+W
            0x54 if ctrl => self.command(id::ONTOP),                // Ctrl+T
            0x4C if ctrl => playlist::toggle(),                     // Ctrl+L
            0x49 if ctrl => dialogs::media_info(),                  // Ctrl+I
            0x50 if ctrl => dialogs::preferences(),                 // Ctrl+P
            0x45 if ctrl => dialogs::video_settings(),              // Ctrl+E
            VK_OEM_MINUS if ctrl => self.add_delay(true, -0.1),
            VK_OEM_PLUS if ctrl => self.add_delay(true, 0.1),
            0x46 if alt => self.open_menubar(0, true),               // Alt+F
            0x50 if alt => self.open_menubar(1, true),               // Alt+P
            0x56 if alt => self.open_menubar(2, true),               // Alt+V
            0x4F if alt => self.open_menubar(3, true),               // Alt+O
            0x48 if alt => self.open_menubar(4, true),               // Alt+H
            0x4C if !ctrl && !alt => playlist::toggle(),            // L
            0x46 if !ctrl && !alt => self.toggle_fullscreen(),      // F
            0x53 if !ctrl && !alt => self.stop(),                   // S
            0x4D if !ctrl && !alt => self.toggle_mute(),            // M
            0x5A if !ctrl && !alt => self.add_delay(false, -0.1),   // Z
            0x58 if !ctrl && !alt => self.add_delay(false, 0.1),    // X
            VK_F10 if !ctrl => self.open_menubar(0, true),
            _ => return false,
        }
        true
    }
}

pub fn fmt_speed(s: f64) -> String {
    let t = format!("{:.2}", s);
    let t = t.trim_end_matches('0');
    if t.ends_with('.') { format!("{t}0") } else { t.to_string() }
}

unsafe extern "C" fn wakeup(d: *mut c_void) {
    PostMessageW(d as HWND, WM_MPV, 0, 0);
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if !app_ready() || app().hwnd.is_null() {
        if msg == WM_NCCALCSIZE && wp != 0 {
            return 0;
        }
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let a = app();
    match msg {
        WM_NCCALCSIZE => {
            if wp != 0 {
                if IsZoomed(hwnd) != 0 && !a.fullscreen {
                    let p = &mut *(lp as *mut NCCALCSIZE_PARAMS);
                    let fx = GetSystemMetricsForDpi(SM_CXFRAME, a.dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, a.dpi);
                    let fy = GetSystemMetricsForDpi(SM_CYFRAME, a.dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, a.dpi);
                    p.rgrc[0].left += fx;
                    p.rgrc[0].right -= fx;
                    p.rgrc[0].top += fy;
                    p.rgrc[0].bottom -= fy;
                }
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_NCHITTEST => a.hit_test(x_of(lp), y_of(lp)) as LRESULT,
        WM_NCACTIVATE => {
            a.active = wp != 0;
            let l = a.layout();
            InvalidateRect(hwnd, &l.title, 0);
            DefWindowProcW(hwnd, msg, wp, -1)
        }
        WM_ACTIVATE => {
            if (wp & 0xFFFF) != 0 {
                SetFocus(hwnd);
            }
            0
        }
        WM_GETMINMAXINFO => {
            let mm = &mut *(lp as *mut MINMAXINFO);
            let l = a.layout();
            let fixed = rh(&l.title) + rh(&l.menubar) + rh(&l.status) + rh(&l.panel) + 2 * l.frame;
            mm.ptMinTrackSize.x = a.min_width();
            mm.ptMinTrackSize.y = fixed + a.px(if a.cfg.show_panel { 40 } else { 60 });
            0
        }
        WM_MOVE => {
            crate::zoom::relayout();
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_SIZE => {
            if wp == SIZE_MINIMIZED as usize && crate::zoom::selecting() {
                crate::zoom::cancel();
            }
            a.apply_layout();
            if wp == SIZE_MINIMIZED as usize && a.cfg.tray && !a.in_tray {
                a.to_tray();
            }
            0
        }
        WM_DPICHANGED => {
            a.set_dpi((wp & 0xFFFF) as u32);
            let r = &*(lp as *const RECT);
            SetWindowPos(hwnd, null_mut(), r.left, r.top, rw(r), rh(r), SWP_NOZORDER | SWP_NOACTIVATE);
            a.apply_layout();
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            a.paint(hdc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = (x_of(lp), y_of(lp));
            let l = a.layout();
            if pt_in(&l.title, x, y) {
                let btns = a.caption_buttons(&l.title);
                if let Some(i) = btns.iter().position(|b| pt_in(b, x, y)) {
                    a.cap_down = Some(i);
                    a.cap_inside = true;
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, &l.title, 0);
                }
                return 0;
            }
            if pt_in(&l.menubar, x, y) {
                let rects = a.menubar_rects();
                if let Some(i) = rects.iter().position(|r| pt_in(r, x, y)) {
                    a.open_menubar(i, false);
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            if let Some(i) = a.cap_down {
                let l = a.layout();
                let inside = pt_in(&a.caption_buttons(&l.title)[i], x_of(lp), y_of(lp));
                if inside != a.cap_inside {
                    a.cap_inside = inside;
                    InvalidateRect(hwnd, &l.title, 0);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            if let Some(i) = a.cap_down.take() {
                ReleaseCapture();
                let l = a.layout();
                InvalidateRect(hwnd, &l.title, 0);
                if pt_in(&a.caption_buttons(&l.title)[i], x_of(lp), y_of(lp)) {
                    match i {
                        0 => {
                            ShowWindow(hwnd, SW_MINIMIZE);
                        }
                        1 => {
                            ShowWindow(hwnd, if a.maximized() { SW_RESTORE } else { SW_MAXIMIZE });
                        }
                        _ => {
                            PostMessageW(hwnd, WM_CLOSE, 0, 0);
                        }
                    }
                }
            }
            0
        }
        WM_CAPTURECHANGED => {
            if a.cap_down.take().is_some() {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_RBUTTONUP => {
            a.show_context_menu();
            0
        }
        WM_LBUTTONDBLCLK => 0,
        WM_KEYDOWN => {
            if !a.on_key(wp as u16, false) {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            0
        }
        WM_SYSKEYDOWN => {
            if wp as u16 == VK_F4 {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            if !a.on_key(wp as u16, true) {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            0
        }
        WM_SYSCHAR => {
            if wp == b' ' as usize {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            0
        }
        WM_SYSCOMMAND => {
            let sc = (wp & 0xFFF0) as u32;
            if sc == SC_KEYMENU && lp == 0 {
                a.open_menubar(0, true);
                return 0;
            }
            if sc == SC_KEYMENU && lp as u8 != b' ' {
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xFFFF) as u16 as i16 as i32;
            a.set_volume(a.volume + if delta > 0 { 5.0 } else { -5.0 });
            0
        }
        WM_TIMER => {
            if wp == TIMER_UI {
                on_timer();
            }
            0
        }
        WM_COVER => {
            crate::audio::cover_arrived(wp, lp as *mut _);
            0
        }
        WM_UPDATE => {
            crate::update::on_result(wp, lp);
            0
        }
        WM_MPV => {
            a.on_mpv();
            0
        }
        WM_CTXMENU => {
            a.show_context_menu();
            0
        }
        WM_TRAY => {
            let ev = (lp as u32) & 0xFFFF;
            if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                a.restore_from_tray();
            } else if ev == WM_RBUTTONUP {
                SetForegroundWindow(hwnd);
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                let build = |_: usize| {
                    vec![
                        MItem::cmd(tr("&Restore", "還原(&R)"), "", id::TRAY_RESTORE),
                        MItem::cmd(tr("&Play / Pause", "播放 / 暫停(&P)"), "", id::PLAYPAUSE),
                        MItem::Sep,
                        MItem::cmd(tr("E&xit", "結束(&X)"), "", id::EXIT),
                    ]
                };
                if let Some(c) = menu::run(hwnd, None, Some(pt), &build, &|_| {}) {
                    app().command(c);
                }
            }
            0
        }
        WM_DROPFILES => {
            let hd = wp as HDROP;
            let n = DragQueryFileW(hd, 0xFFFF_FFFF, null_mut(), 0);
            let mut v = Vec::new();
            for i in 0..n {
                let len = DragQueryFileW(hd, i, null_mut(), 0);
                let mut buf = vec![0u16; len as usize + 1];
                DragQueryFileW(hd, i, buf.as_mut_ptr(), len + 1);
                v.push(from_wide(&buf));
            }
            DragFinish(hd);
            SetForegroundWindow(hwnd);
            a.open_paths(v);
            0
        }
        WM_COPYDATA => {
            let cd = &*(lp as *const COPYDATASTRUCT);
            if cd.dwData == COPYDATA_OPEN && !cd.lpData.is_null() {
                let s = std::slice::from_raw_parts(cd.lpData as *const u16, cd.cbData as usize / 2);
                let text = from_wide(s);
                a.restore_from_tray();
                let paths: Vec<String> = text.split('\n').map(|s| s.to_string()).filter(|s| !s.is_empty()).collect();
                a.open_paths(paths);
            }
            1
        }
        WM_CLOSE => {
            save_state();
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_UI);
            if a.in_tray {
                let nid = a.tray_data();
                Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            if let Some(m) = a.mpv.take() {
                if a.cfg.resume && a.loaded && !a.eof && a.time > 5.0 {
                    m.command(&["write-watch-later-config"]);
                }
                drop(m);
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn save_state() {
    let a = app();
    if a.fullscreen {
        a.toggle_fullscreen();
    }
    let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
    wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
    GetWindowPlacement(a.hwnd, &mut wp);
    let r = wp.rcNormalPosition;
    if a.cfg.remember_window {
        a.cfg.win = Some((r.left, r.top, rw(&r), rh(&r)));
        a.cfg.win_max = wp.showCmd == SW_SHOWMAXIMIZED as u32;
    } else {
        a.cfg.win = None;
        a.cfg.win_max = false;
    }
    if a.cfg.remember_volume {
        a.cfg.volume = a.volume.round() as i32;
    }
    a.cfg.save();
}

unsafe fn on_timer() {
    let a = app();
    // LCD message expiry
    if let Some((_, t)) = &a.lcd_msg {
        if t.elapsed() > Duration::from_millis(1800) {
            a.lcd_msg = None;
            a.inv_panel();
        }
    }
    let mut cur = POINT { x: 0, y: 0 };
    GetCursorPos(&mut cur);
    // fullscreen control panel auto-hide
    if a.fullscreen {
        let mut wr = empty();
        GetWindowRect(a.hwnd, &mut wr);
        // the control panel no longer pops up at the bottom edge; the right edge reveals the playlist
        if a.fs_panel {
            a.fs_panel = false;
            a.apply_layout();
        }
        let fg = GetForegroundWindow();
        let ours = fg == a.hwnd || (!fg.is_null() && fg == a.playlist_wnd);
        if a.playlist_wnd.is_null() {
            if ours && a.modal == 0 && pt_in(&wr, cur.x, cur.y) && cur.x >= wr.right - a.px(4) {
                // unpinned: hides again when the mouse leaves; pinned: stays
                a.fs_auto_playlist = !a.cfg.playlist_pin;
                playlist::open(a.edit_mode);
            }
        } else if a.fs_auto_playlist {
            // auto-shown: hide again once the mouse leaves the playlist
            let mut pr = empty();
            GetWindowRect(a.playlist_wnd, &mut pr);
            if !pt_in(&pr, cur.x, cur.y) && GetCapture().is_null() && a.modal == 0 {
                a.fs_auto_playlist = false;
                playlist::close();
            }
        }
    }
    crate::osd::update(cur);
    a.hover_tick(cur);
    crate::audio::tick(cur);
    // tooltip
    panel::tooltip_tick(cur);
    // keep keyboard focus on the main window (mpv's child window may grab it)
    if GetForegroundWindow() == a.hwnd && GetFocus() != a.hwnd && a.modal == 0 {
        let f = GetFocus();
        if f.is_null() || f == a.video || GetParent(f) == a.video || IsChild(a.video, f) != 0 {
            SetFocus(a.hwnd);
        }
    }
}

pub unsafe extern "system" fn video_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            let mut r = empty();
            GetClientRect(hwnd, &mut r);
            fill(wp as HDC, &r, crate::audio::video_bg());
            1
        }
        WM_LBUTTONDBLCLK => {
            let a = app();
            // the first click of the double-click toggled play/pause: undo it
            if std::mem::take(&mut a.click_paused) {
                a.play_pause();
            }
            a.toggle_fullscreen();
            0
        }
        WM_LBUTTONDOWN => {
            let a = app();
            SetFocus(a.hwnd);
            // fullscreen: a single click on the picture toggles play/pause
            a.click_paused = a.fullscreen && a.loaded && !a.stopped && !a.eof;
            if a.click_paused {
                a.play_pause();
            }
            0
        }
        WM_RBUTTONUP => {
            app().show_context_menu();
            0
        }
        WM_DROPFILES => SendMessageW(app().hwnd, msg, wp, lp),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn register_class(hinst: HINSTANCE, name: &str, proc_: WNDPROC, style: u32, bg: HBRUSH, icon: HICON) {
    let cls = wz(name);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style,
        lpfnWndProc: proc_,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: icon,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: bg,
        lpszMenuName: null(),
        lpszClassName: cls.as_ptr(),
        hIconSm: icon,
    };
    RegisterClassExW(&wc);
}

pub fn run() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
        let cfg = Settings::load();
        i18n::set_zh(cfg.lang_zh);
        skin::init();
        skin::set(cfg.skin);
        let args: Vec<String> = std::env::args().skip(1).collect();

        if cfg.single_instance {
            CreateMutexW(null(), 0, wz("AwayMPEG.Player.SingleInstance").as_ptr());
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let other = FindWindowW(wz(MAIN_CLASS).as_ptr(), null());
                if !other.is_null() {
                    let text = wz(&args.join("\n"));
                    let cd = COPYDATASTRUCT { dwData: COPYDATA_OPEN, cbData: (text.len() * 2) as u32, lpData: text.as_ptr() as *mut c_void };
                    SendMessageW(other, WM_COPYDATA, 0, &cd as *const _ as LPARAM);
                    SetForegroundWindow(other);
                    return;
                }
            }
        }

        let hinst = GetModuleHandleW(null()) as HINSTANCE;
        let mut a = Box::new(App::new(hinst, cfg));
        a.set_dpi(GetDpiForSystem());
        a.icon_big = app_icon(GetSystemMetricsForDpi(SM_CXICON, a.dpi));
        a.icon_small = app_icon(GetSystemMetricsForDpi(SM_CXSMICON, a.dpi));
        register_class(hinst, MAIN_CLASS, Some(main_proc), CS_DBLCLKS, null_mut(), a.icon_big);
        register_class(hinst, VIDEO_CLASS, Some(video_proc), CS_DBLCLKS, GetStockObject(BLACK_BRUSH) as HBRUSH, null_mut());
        register_class(hinst, crate::audio::CLASS, Some(crate::audio::proc_), CS_DBLCLKS, null_mut(), null_mut());
        register_class(hinst, panel::CLASS, Some(panel::panel_proc), 0, null_mut(), null_mut());
        register_class(hinst, TIP_CLASS, Some(panel::tip_proc), 0, null_mut(), null_mut());
        register_class(hinst, crate::osd::CLASS, Some(crate::osd::proc_), CS_DBLCLKS, null_mut(), null_mut());
        register_class(hinst, crate::zoom::CLASS, Some(crate::zoom::proc_), 0, null_mut(), null_mut());
        menu::register(hinst);
        dialog::register(hinst);
        APP = Box::into_raw(a);
        playlist::load_tags();
        let a = app();

        // initial placement
        let sys = GetDpiForSystem() as i32;
        let (mut x, mut y, mut w, mut h) = (CW_USEDEFAULT, CW_USEDEFAULT, 640 * sys / 96, 580 * sys / 96);
        if let (true, Some((wx, wy, ww, wh))) = (a.cfg.remember_window, a.cfg.win) {
            let r = rc(wx, wy, wx + ww, wy + wh);
            if !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_null() {
                (x, y, w, h) = (wx, wy, ww, wh);
            }
        }
        if x == CW_USEDEFAULT {
            let hm = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(hm, &mut mi);
            x = mi.rcWork.left + (rw(&mi.rcWork) - w) / 2;
            y = mi.rcWork.top + (rh(&mi.rcWork) - h) / 2;
        }
        let hwnd = CreateWindowExW(
            0,
            wz(MAIN_CLASS).as_ptr(),
            wz("AwayMPEG Player").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        a.hwnd = hwnd;
        let dpi = GetDpiForWindow(hwnd);
        if dpi != a.dpi {
            a.set_dpi(dpi);
        }
        skin::corners(hwnd);
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, a.icon_big as LPARAM);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, a.icon_small as LPARAM);
        a.video = CreateWindowExW(
            WS_EX_ACCEPTFILES,
            wz(VIDEO_CLASS).as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
            0,
            0,
            10,
            10,
            hwnd,
            null_mut(),
            hinst,
            null(),
        );
        a.audio.hwnd = CreateWindowExW(
            WS_EX_ACCEPTFILES,
            wz(crate::audio::CLASS).as_ptr(),
            null(),
            WS_CHILD | WS_CLIPSIBLINGS,
            0,
            0,
            10,
            10,
            hwnd,
            null_mut(),
            hinst,
            null(),
        );
        a.panel = CreateWindowExW(0, wz(panel::CLASS).as_ptr(), null(), WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS, 0, 0, 10, 10, hwnd, null_mut(), hinst, null());
        a.tip = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            wz(TIP_CLASS).as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            10,
            10,
            hwnd,
            null_mut(),
            hinst,
            null(),
        );
        skin::corners(a.tip);
        DragAcceptFiles(hwnd, 1);
        crate::osd::create(hwnd, hinst);
        crate::zoom::create(hwnd, hinst);
        // no IME on the player windows: single-letter hotkeys (L, S, M...) must work
        // even when a Chinese input method is active
        for w in [hwnd, a.video, a.audio.hwnd, a.panel] {
            windows_sys::Win32::UI::Input::Ime::ImmAssociateContextEx(w, std::ptr::null_mut(), 0);
        }
        SetWindowPos(hwnd, null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        a.apply_layout();
        ShowWindow(hwnd, if a.cfg.win_max && a.cfg.remember_window { SW_SHOWMAXIMIZED } else { SW_SHOW });
        UpdateWindow(hwnd);
        if a.cfg.on_top {
            a.set_on_top(true);
        }

        a.init_mpv();
        if a.mpv.is_none() {
            a.show_load_error();
        }
        SetTimer(hwnd, TIMER_UI, 100, None);
        if a.cfg.check_update {
            crate::update::check(false); // background, never delays playback
        }
        if !args.is_empty() {
            app().open_paths(args);
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
