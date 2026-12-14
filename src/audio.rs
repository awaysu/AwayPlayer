//! What the video area shows while a sound file plays: cover art, title and a spectrum.
//!
//! The still part (cover, text, background) is our own child window. The spectrum is drawn by
//! mpv itself: a `lavfi-complex` graph turns the sound into bars, shown in the normal video
//! window, which is shrunk to a strip at the bottom. Cover art comes from the Windows shell
//! (embedded pictures) or from cover.jpg / folder.jpg next to the file, on a worker thread.
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Globalization::{MultiByteToWideChar, CP_ACP, MB_ERR_INVALID_CHARS};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Shell::SHCreateItemFromParsingName;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::app::{app, WM_COVER};
use crate::gfx::*;
use crate::icons;
use crate::skin;
use crate::util::*;

pub const CLASS: &str = "AwayMPEG.Audio";

/// A picture as 0x00RRGGBB pixels, top row first.
pub struct Cover {
    w: i32,
    h: i32,
    px: Vec<u32>,
}

pub struct State {
    pub hwnd: HWND,
    /// the current file is a sound file
    on: bool,
    /// which load a cover belongs to (late ones are dropped)
    seq: usize,
    cover: Option<Cover>,
    title: String,
    artist: String,
    album: String,
    /// last mouse movement over the view, to hide the cursor in fullscreen
    moved: (POINT, Instant),
}

impl State {
    pub fn new() -> State {
        State {
            hwnd: null_mut(),
            on: false,
            seq: 0,
            cover: None,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            moved: (POINT { x: 0, y: 0 }, Instant::now()),
        }
    }
    pub fn on(&self) -> bool {
        self.on
    }
}

pub fn is_audio(path: &str) -> bool {
    AUDIO_EXTS.contains(&ext_of(path).as_str())
}

// ---------------------------------------------------------------- colours

const LCD_SOFT: u32 = rgb(0x3F, 0xA8, 0x3F);

/// Solid colour behind the spectrum; the background above fades into it.
fn base() -> u32 {
    if !skin::blue() {
        return LCD_BG;
    }
    match &app().audio.cover {
        Some(c) => {
            let n = c.px.len().max(1) as u64;
            let sum = |sh: u32| c.px.iter().map(|p| ((p >> sh) & 0xFF) as u64).sum::<u64>() / n;
            let f = |v: u64| (v as f64 * 0.22) as u8 + 8;
            rgb(f(sum(16)), f(sum(8)), f(sum(0)))
        }
        None => skin::BAR,
    }
}

fn hex(c: u32) -> String {
    format!("{:02X}{:02X}{:02X}", c & 0xFF, (c >> 8) & 0xFF, (c >> 16) & 0xFF)
}

/// 48 bars; the classic skin splits them into LED segments.
fn graph() -> String {
    let (rows, color, grid) = if skin::blue() { (120, skin::STRONG, "h=0:t=4") } else { (24, LCD_FG, "h=10:t=3") };
    format!(
        "[aid1]asplit[ao][s];[s]aformat=channel_layouts=mono,showfreqs=s=48x{rows}:mode=bar:ascale=cbrt:fscale=log:win_size=2048:averaging=2:rate=30:colors=0x{},scale=768:240:flags=neighbor,drawgrid=w=16:{grid}:c=black@0:replace=1,format=rgba[vo]",
        hex(color)
    )
}

unsafe fn set_background(on: bool) {
    if let Some(m) = app().m() {
        m.set_str("background-color", &format!("#{}", if on { hex(base()) } else { "000000".into() }));
    }
}

// ---------------------------------------------------------------- called by the app

/// A file is about to be loaded. Returns the per-file mpv options it needs.
pub unsafe fn prepare(path: &str) -> Option<String> {
    let a = app();
    a.audio.seq += 1;
    a.audio.on = is_audio(path);
    a.audio.cover = None;
    a.audio.artist.clear();
    a.audio.album.clear();
    a.audio.title = stem(path);
    set_background(a.audio.on);
    if !a.audio.on {
        return None;
    }
    if crate::zoom::active() {
        crate::zoom::toggle();
    }
    if !is_url(path) {
        let (path, seq, hwnd) = (path.to_string(), a.audio.seq, a.hwnd as usize);
        std::thread::spawn(move || unsafe {
            if let Some(c) = find_cover(&path) {
                let p = Box::into_raw(Box::new(c));
                if PostMessageW(hwnd as HWND, WM_COVER, seq, p as LPARAM) == 0 {
                    drop(Box::from_raw(p));
                }
            }
        });
    }
    let g = graph();
    Some(format!("keepaspect=no,lavfi-complex=%{}%{g}", g.len()))
}

/// WM_COVER from the worker thread.
pub unsafe fn cover_arrived(seq: usize, p: *mut Cover) {
    let c = Box::from_raw(p);
    let a = app();
    if seq == a.audio.seq && a.audio.on {
        a.audio.cover = Some(*c);
        set_background(true);
        invalidate();
    }
}

/// The file is open: read its tags.
pub unsafe fn read_tags() {
    let a = app();
    if !a.audio.on {
        return;
    }
    let tag = |k: &str| a.m().and_then(|m| m.get_str(&format!("metadata/by-key/{k}"))).map(|s| fix_encoding(s.trim())).filter(|s| !s.is_empty());
    let (title, artist, album) = (tag("title"), tag("artist"), tag("album"));
    if let Some(t) = title {
        a.audio.title = t;
    }
    a.audio.artist = artist.unwrap_or_default();
    a.audio.album = album.unwrap_or_default();
    invalidate();
}

/// Nothing is playing any more.
pub unsafe fn close() {
    let a = app();
    if a.audio.on {
        a.audio.on = false;
        a.audio.cover = None;
        set_background(false);
        a.apply_layout();
    }
}

/// The skin changed while a sound file is open.
pub unsafe fn reskin() {
    if app().audio.on {
        if let Some(m) = app().m() {
            m.set_str("lavfi-complex", &graph());
        }
        set_background(true);
        invalidate();
    }
}

pub unsafe fn invalidate() {
    InvalidateRect(app().audio.hwnd, null(), 0);
}

/// Height of the bottom part (spectrum and its margins) for a video area.
fn bottom_h(v: &RECT) -> i32 {
    (rh(v) * 27 / 100).clamp(app().px(40).min(rh(v) / 2), app().px(210))
}

/// Where the spectrum (the mpv window) goes inside the video area.
fn strip(v: &RECT) -> RECT {
    let a = app();
    let side = (rw(v) / 20).max(a.px(8));
    rc(v.left + side, v.bottom - bottom_h(v), v.right - side, v.bottom - (rh(v) / 24).max(a.px(6)))
}

/// Place the view and the mpv window in the video area `v`.
pub unsafe fn place(video: HWND, v: &RECT) {
    let h = app().audio.hwnd;
    if app().audio.on {
        let s = strip(v);
        SetWindowPos(video, HWND_TOP, s.left, s.top, rw(&s), rh(&s), SWP_NOACTIVATE);
        SetWindowPos(h, video, v.left, v.top, rw(v), rh(v), SWP_NOACTIVATE | SWP_SHOWWINDOW);
        invalidate();
        InvalidateRect(video, null(), 1);
    } else {
        ShowWindow(h, SW_HIDE);
        MoveWindow(video, v.left, v.top, rw(v), rh(v), 1);
    }
}

/// Background of the mpv window before it has drawn anything.
pub fn video_bg() -> u32 {
    if app().audio.on { base() } else { BLACK }
}

/// UI timer: in fullscreen the cursor disappears after a moment, as it does over a video.
pub unsafe fn tick(cur: POINT) {
    let a = app();
    if cur.x != a.audio.moved.0.x || cur.y != a.audio.moved.0.y {
        a.audio.moved = (cur, Instant::now());
    } else if cursor_hidden() && WindowFromPoint(cur) == a.audio.hwnd {
        SetCursor(null_mut());
    }
}
fn cursor_hidden() -> bool {
    let a = app();
    a.fullscreen && a.modal == 0 && a.menu_open.is_none() && a.audio.moved.1.elapsed() > Duration::from_millis(1500)
}

// ---------------------------------------------------------------- tags

fn stem(path: &str) -> String {
    let n = file_name(path);
    match n.rfind('.') {
        Some(i) if i > 0 => n[..i].to_string(),
        _ => n,
    }
}

/// Old MP3 tags hold text in the system code page (Big5 ...) but claim to be Latin-1.
fn fix_encoding(s: &str) -> String {
    let high = s.chars().filter(|c| *c as u32 >= 0x80).count();
    let all = s.chars().filter(|c| !c.is_whitespace()).count();
    // mostly high bytes: a few accents in a western name are left alone
    if high * 2 < all || high < 2 || s.chars().any(|c| c as u32 > 0xFF) {
        return s.to_string();
    }
    let b: Vec<u8> = s.chars().map(|c| c as u32 as u8).collect();
    decode(&b, CP_ACP).unwrap_or_else(|| s.to_string())
}

fn decode(b: &[u8], cp: u32) -> Option<String> {
    unsafe {
        let mut w = vec![0u16; b.len()];
        let n = MultiByteToWideChar(cp, MB_ERR_INVALID_CHARS, b.as_ptr(), b.len() as i32, w.as_mut_ptr(), w.len() as i32);
        (n > 0).then(|| String::from_utf16_lossy(&w[..n as usize]))
    }
}

// ---------------------------------------------------------------- cover art

unsafe fn find_cover(path: &str) -> Option<Cover> {
    let full = std::path::absolute(path).ok()?;
    let co = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
    let mut c = shell_thumb(&full.to_string_lossy());
    if c.is_none() {
        if let Some(dir) = full.parent() {
            'search: for n in ["cover", "folder", "front", "album"] {
                for e in ["jpg", "jpeg", "png"] {
                    let f = dir.join(format!("{n}.{e}"));
                    if f.is_file() {
                        c = shell_thumb(&f.to_string_lossy());
                        if c.is_some() {
                            break 'search;
                        }
                    }
                }
            }
        }
    }
    if co >= 0 {
        CoUninitialize();
    }
    c
}

/// IShellItemImageFactory (windows-sys has no COM interfaces).
#[repr(C)]
struct FactoryVtbl {
    query: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_image: unsafe extern "system" fn(*mut c_void, SIZE, u32, *mut HBITMAP) -> HRESULT,
}
const IID_FACTORY: GUID = GUID::from_u128(0xbcc18b79_ba16_442f_80c4_8a59c30c463b);
const THUMBNAIL_ONLY: u32 = 0x8;

/// The picture Explorer shows for a file; None when it would only be a file type icon.
unsafe fn shell_thumb(path: &str) -> Option<Cover> {
    let mut obj: *mut c_void = null_mut();
    if SHCreateItemFromParsingName(wz(path).as_ptr(), null_mut(), &IID_FACTORY, &mut obj) < 0 || obj.is_null() {
        return None;
    }
    let vt = &**(obj as *mut *const FactoryVtbl);
    let mut bmp: HBITMAP = null_mut();
    let r = (vt.get_image)(obj, SIZE { cx: 768, cy: 768 }, THUMBNAIL_ONLY, &mut bmp);
    (vt.release)(obj);
    if r < 0 || bmp.is_null() {
        return None;
    }
    let mut bm: BITMAP = std::mem::zeroed();
    GetObjectW(bmp as HGDIOBJ, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut c_void);
    let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
    let mut px = vec![0u32; (w.max(0) * h) as usize];
    let dc = GetDC(null_mut());
    let mut bi = dib(w, h);
    let n = if px.is_empty() { 0 } else { GetDIBits(dc, bmp, 0, h as u32, px.as_mut_ptr() as *mut c_void, &mut bi, DIB_RGB_COLORS) };
    ReleaseDC(null_mut(), dc);
    DeleteObject(bmp as HGDIOBJ);
    (n == h).then_some(Cover { w, h, px })
}

fn dib(w: i32, h: i32) -> BITMAPINFO {
    let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    bi
}

// ---------------------------------------------------------------- drawing

type Rgb = [f32; 3];

fn from_px(p: u32) -> Rgb {
    [((p >> 16) & 0xFF) as f32, ((p >> 8) & 0xFF) as f32, (p & 0xFF) as f32]
}
fn from_ref(c: u32) -> Rgb {
    [(c & 0xFF) as f32, ((c >> 8) & 0xFF) as f32, ((c >> 16) & 0xFF) as f32]
}
fn to_px(c: Rgb) -> u32 {
    let f = |v: f32| (v + 0.5).clamp(0.0, 255.0) as u32;
    (f(c[0]) << 16) | (f(c[1]) << 8) | f(c[2])
}
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn sample(px: &[Rgb], w: usize, h: usize, x: f32, y: f32) -> Rgb {
    let (x, y) = (x.clamp(0.0, (w - 1) as f32), y.clamp(0.0, (h - 1) as f32));
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    mix(mix(px[y0 * w + x0], px[y0 * w + x1], fx), mix(px[y1 * w + x0], px[y1 * w + x1], fx), fy)
}

/// Average colour of a block of the cover.
fn block(c: &Cover, x0: f32, y0: f32, x1: f32, y1: f32) -> Rgb {
    let xa = (x0 as i32).clamp(0, c.w - 1);
    let ya = (y0 as i32).clamp(0, c.h - 1);
    let xb = (x1.ceil() as i32).clamp(xa + 1, c.w);
    let yb = (y1.ceil() as i32).clamp(ya + 1, c.h);
    let mut s = [0f32; 3];
    for y in ya..yb {
        for x in xa..xb {
            let p = from_px(c.px[(y * c.w + x) as usize]);
            for i in 0..3 {
                s[i] += p[i];
            }
        }
    }
    let n = ((xb - xa) * (yb - ya)) as f32;
    [s[0] / n, s[1] / n, s[2] / n]
}

/// The cover, enlarged, blurred and darkened, fading into `base` from `fade` downwards.
fn blurred(c: &Cover, w: i32, h: i32, fade: i32, base: Rgb) -> Vec<u32> {
    const N: usize = 12;
    let (bw, bh) = (c.w as f32 / N as f32, c.h as f32 / N as f32);
    let small: Vec<Rgb> = (0..N * N)
        .map(|i| {
            let (x, y) = ((i % N) as f32, (i / N) as f32);
            // neighbouring blocks overlap, which blurs a little more
            block(c, (x - 0.7) * bw, (y - 0.7) * bh, (x + 1.7) * bw, (y + 1.7) * bh)
        })
        .collect();
    // fill the area, keeping the proportions of the cover
    let s = (w as f32 / c.w as f32).max(h as f32 / c.h as f32);
    let (ox, oy) = ((w as f32 - c.w as f32 * s) / 2.0, (h as f32 - c.h as f32 * s) / 2.0);
    let start = fade as f32 * 0.35;
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let t = ((y as f32 - start) / (fade as f32 - start).max(1.0)).clamp(0.0, 1.0);
        for x in 0..w {
            if t >= 1.0 {
                out.push(to_px(base));
                continue;
            }
            let p = sample(&small, N, N, (x as f32 - ox) / s / bw - 0.5, (y as f32 - oy) / s / bh - 0.5);
            let p = [p[0] * 0.45, p[1] * 0.45, p[2] * 0.45];
            out.push(to_px(mix(p, base, t * t * (3.0 - 2.0 * t))));
        }
    }
    out
}

/// Draw the cover into `out` with rounded corners.
fn blit_cover(out: &mut [u32], w: i32, h: i32, c: &Cover, r: &RECT, radius: f32) {
    let (dw, dh) = (rw(r) as f32, rh(r) as f32);
    let (sx, sy) = (c.w as f32 / dw, c.h as f32 / dh);
    for y in r.top.max(0)..r.bottom.min(h) {
        for x in r.left.max(0)..r.right.min(w) {
            let (fx, fy) = ((x - r.left) as f32, (y - r.top) as f32);
            // distance outside the rounded outline
            let qx = (fx + 0.5 - dw / 2.0).abs() - dw / 2.0 + radius;
            let qy = (fy + 0.5 - dh / 2.0).abs() - dh / 2.0 + radius;
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
            let a = (0.5 - d).clamp(0.0, 1.0);
            if a > 0.0 {
                let o = &mut out[(y * w + x) as usize];
                *o = to_px(mix(from_px(*o), block(c, fx * sx, fy * sy, (fx + 1.0) * sx, (fy + 1.0) * sy), a));
            }
        }
    }
}

unsafe fn font(height: i32, weight: i32) -> HFONT {
    let mut lf: LOGFONTW = std::mem::zeroed();
    GetObjectW(app().font as HGDIOBJ, std::mem::size_of::<LOGFONTW>() as i32, &mut lf as *mut _ as *mut c_void);
    lf.lfHeight = -height;
    lf.lfWeight = weight;
    CreateFontIndirectW(&lf)
}

unsafe fn paint(hwnd: HWND) {
    let mut cr = empty();
    GetClientRect(hwnd, &mut cr);
    let (w, h) = (cr.right, cr.bottom);
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let target = BeginPaint(hwnd, &mut ps);
    if w >= 8 && h >= 8 {
        let b = begin_buf(target, w, h);
        draw(b.dc, &cr);
        b.finish();
    }
    EndPaint(hwnd, &ps);
}

unsafe fn draw(dc: HDC, cr: &RECT) {
    let a = app();
    let s = &a.audio;
    let (w, h) = (cr.right, cr.bottom);
    let blue = skin::blue();
    let k = a.k;
    let base_c = base();
    let top_h = h - bottom_h(cr);

    // picture and text: side by side, or stacked when the area is narrow
    let wide = w * 10 > top_h * 13;
    let side = if wide { (top_h * 74 / 100).min(w * 38 / 100) } else { (top_h * 56 / 100).min(w * 70 / 100) }.max(8);
    let th = (side / 8).clamp(a.px(13), a.px(44));
    let sh = (th * 62 / 100).max(a.px(11));
    let (ft, fs) = (font(th, 700), font(sh, 400));
    let gap = if wide { side / 8 + a.px(6) } else { a.px(8) };
    let text_w = if wide { w - side - gap - w / 10 } else { w * 9 / 10 }.max(8);
    let wrap = DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS | DT_EDITCONTROL;
    let align = if wide { DT_LEFT } else { DT_CENTER };

    let old = SelectObject(dc, ft as HGDIOBJ);
    let mut tr = rc(0, 0, text_w, 0);
    let title = wz(&s.title);
    DrawTextW(dc, title.as_ptr(), -1, &mut tr, wrap | DT_CALCRECT);
    let (_, line) = text_size(dc, "Ag", DT_NOPREFIX);
    let title_h = rh(&tr).min(line * if wide { 2 } else { 1 });
    let title_w = rw(&tr).min(text_w);
    SelectObject(dc, fs as HGDIOBJ);
    let (_, sub_line) = text_size(dc, "Ag", DT_NOPREFIX);
    let subs: Vec<&str> = [s.artist.as_str(), s.album.as_str()].into_iter().filter(|t| !t.is_empty()).collect();
    let sub_w = subs.iter().map(|t| text_size(dc, t, DT_NOPREFIX).0).max().unwrap_or(0).min(text_w);
    let sub_gap = th / 3;
    let text_h = title_h + subs.len() as i32 * (sub_line + sub_gap / 2) + if subs.is_empty() { 0 } else { sub_gap };

    let pic;
    let text_r;
    if wide {
        let tw = title_w.max(sub_w);
        let x = (w - side - gap - tw) / 2;
        // a little above the middle of the empty space looks centred with the spectrum below
        let y = (top_h - side) / 2 + top_h / 30;
        pic = rc(x, y, x + side, y + side);
        text_r = rc(pic.right + gap, y + (side - text_h) / 2, pic.right + gap + tw + k, y + (side + text_h) / 2);
    } else {
        let y = ((top_h - side - gap - text_h) / 2).max(a.px(6));
        pic = rc((w - side) / 2, y, (w - side) / 2 + side, y + side);
        text_r = rc((w - text_w) / 2, pic.bottom + gap, (w + text_w) / 2, pic.bottom + gap + text_h);
    }

    // background
    match &s.cover {
        Some(c) => {
            let mut px = if blue { blurred(c, w, h, top_h, from_ref(base_c)) } else { vec![to_px(from_ref(base_c)); (w * h) as usize] };
            // the whole picture fits into the square
            let f = side as f32 / c.w.max(c.h) as f32;
            let (pw, ph) = (((c.w as f32 * f) as i32).max(1), ((c.h as f32 * f) as i32).max(1));
            let r = rc(pic.left + (side - pw) / 2, pic.top + (side - ph) / 2, pic.left + (side + pw) / 2, pic.top + (side + ph) / 2);
            blit_cover(&mut px, w, h, c, &r, if blue { side as f32 / 20.0 } else { 0.0 });
            let bi = dib(w, h);
            SetDIBitsToDevice(dc, 0, 0, w as u32, h as u32, 0, 0, 0, h as u32, px.as_ptr() as *const c_void, &bi, DIB_RGB_COLORS);
            if !blue {
                let o = rc(r.left - 2 * k, r.top - 2 * k, r.right + 2 * k, r.bottom + 2 * k);
                ring(dc, &o, LCD_SOFT, LCD_SOFT, k);
            }
        }
        None if blue => {
            let (c0, c1) = (from_ref(skin::BG), from_ref(base_c));
            for y in 0..h {
                let p = to_px(mix(c0, c1, (y as f32 / top_h.max(1) as f32).min(1.0)));
                fillr(dc, 0, y, w, y + 1, rgb((p >> 16) as u8, (p >> 8) as u8, p as u8));
            }
            skin::round(dc, &pic, side / 10, Some(skin::CARD), Some((skin::LINE, k)));
            skin::icon(dc, skin::ico::MUSIC, &pic, side * 6 / 10, skin::ACCENT);
        }
        None => {
            fill(dc, cr, base_c);
            ring(dc, &pic, LCD_MID, LCD_MID, 2 * k);
            let (nw, nh) = pix_size(icons::NOTE);
            let z = (side * 6 / 10 / nh).max(1);
            pixmap(dc, icons::NOTE, pic.left + (side - nw * z) / 2, pic.top + (side - nh * z) / 2, z, LCD_FG);
        }
    }

    // text
    let (c1, c2, c3) = match (blue, s.cover.is_some()) {
        (true, true) => (WHITE, rgb(222, 226, 232), rgb(178, 184, 194)),
        (true, false) => (skin::TEXT, skin::HEAD, skin::DIM),
        _ => (LCD_FG, LCD_SOFT, LCD_SOFT),
    };
    SetBkMode(dc, TRANSPARENT as i32);
    SelectObject(dc, ft as HGDIOBJ);
    SetTextColor(dc, c1);
    let mut r = rc(text_r.left, text_r.top, text_r.right, text_r.top + title_h);
    DrawTextW(dc, title.as_ptr(), -1, &mut r, wrap | align);
    SelectObject(dc, fs as HGDIOBJ);
    let mut y = text_r.top + title_h + sub_gap;
    for t in &subs {
        let c = if *t == s.artist { c2 } else { c3 };
        text(dc, t, &rc(text_r.left, y, text_r.right, y + sub_line), DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX | align, c);
        y += sub_line + sub_gap / 2;
    }
    SelectObject(dc, old);
    DeleteObject(ft as HGDIOBJ);
    DeleteObject(fs as HGDIOBJ);
}

pub unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_SETCURSOR if cursor_hidden() => {
            SetCursor(null_mut());
            1
        }
        // clicks, double click, menu and dropped files work as on a video
        _ => crate::app::video_proc(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big5_tags() {
        let b = [0xAE, 0x4C, 0xA4, 0xE9]; // 夏日
        assert_eq!(decode(&b, 950).as_deref(), Some("夏日"));
        // western names and real Unicode stay as they are
        for s in ["Motörhead", "Beyoncé", "夏日的海邊", "Plain"] {
            assert_eq!(fix_encoding(s), s);
        }
    }

    #[test]
    fn sound_files() {
        assert!(is_audio("C:\\a\\x.MPA") && is_audio("x.aac") && is_audio("x.wma") && !is_audio("x.mp4"));
        assert_eq!(stem("C:\\a\\song.one.mp3"), "song.one");
    }

    #[test]
    fn colours() {
        assert_eq!(hex(rgb(0x5B, 0x9F, 0xE5)), "5B9FE5");
        assert_eq!(to_px(from_ref(rgb(1, 2, 3))), 0x010203);
    }
}
