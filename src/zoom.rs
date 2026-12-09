//! Zoom: pick an area of the picture (same aspect ratio as the picture) with a
//! movable / resizable frame, click inside it and the video plays magnified to that area.
//! The zoom button on the control panel starts picking; pressed again it cancels.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::app::app;
use crate::util::*;

pub const CLASS: &str = "AwayMPEG.Zoom";

/// smallest area: 1/10 of the picture (10x zoom)
const MIN_F: f64 = 0.1;

static mut HWND_SEL: HWND = null_mut();
/// the picked area as fractions of the displayed picture: left, top, size (width = height fraction)
static mut SEL: (f64, f64, f64) = (0.25, 0.25, 0.5);
static mut ZOOMED: bool = false;
static mut DRAG: Option<Drag> = None;

#[derive(Clone, Copy)]
enum Kind {
    /// moving the frame (a click without moving applies the zoom)
    Move,
    /// resizing from a corner; (ax, ay) is the fixed opposite corner, (sx, sy) the drag direction
    Resize { ax: f64, ay: f64, sx: f64, sy: f64 },
    /// drawing a new frame from (ax, ay) outside the current one
    New { ax: f64, ay: f64 },
}

#[derive(Clone, Copy)]
struct Drag {
    kind: Kind,
    x0: i32,
    y0: i32,
    start: (f64, f64, f64),
    moved: bool,
}

pub unsafe fn create(owner: HWND, hinst: HINSTANCE) {
    HWND_SEL = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        wz(CLASS).as_ptr(),
        null(),
        WS_POPUP,
        0,
        0,
        10,
        10,
        owner,
        null_mut(),
        hinst,
        null(),
    );
    windows_sys::Win32::UI::Input::Ime::ImmAssociateContextEx(HWND_SEL, null_mut(), 0);
}

/// The area frame is on screen.
pub fn selecting() -> bool {
    unsafe { !HWND_SEL.is_null() && IsWindowVisible(HWND_SEL) != 0 }
}

/// The frame is being dragged (the fullscreen bar stays hidden meanwhile).
pub fn dragging() -> bool {
    unsafe { matches!(DRAG, Some(_)) }
}

/// Zoom button state: picking an area or playing zoomed.
pub fn active() -> bool {
    selecting() || unsafe { ZOOMED }
}

/// A video is loaded, so there is a picture to zoom into.
pub fn available() -> bool {
    let a = app();
    a.loaded && a.vw > 0 && a.vh > 0
}

/// Zoom button: start picking an area; pressed again it cancels the pick or the zoom.
pub unsafe fn toggle() {
    if active() {
        cancel();
        return;
    }
    if !available() {
        return;
    }
    SEL = (0.25, 0.25, 0.5);
    place();
    app().inv_panel();
}

/// Hide the frame and play the full picture again.
pub unsafe fn cancel() {
    end_drag();
    if selecting() {
        ShowWindow(HWND_SEL, SW_HIDE);
    }
    if ZOOMED {
        ZOOMED = false;
        if let Some(m) = app().m() {
            m.set_f64("video-zoom", 0.0);
            m.set_f64("video-pan-x", 0.0);
            m.set_f64("video-pan-y", 0.0);
        }
    }
    app().inv_panel();
}

/// Zoom the video to the picked area.
pub unsafe fn apply() {
    if !selecting() {
        return;
    }
    end_drag();
    ShowWindow(HWND_SEL, SW_HIDE);
    let (x, y, f) = SEL;
    if let Some(m) = app().m() {
        // the pan unit is the size of the zoomed picture: centre the area's middle on screen
        m.set_f64("video-zoom", (1.0 / f).log2());
        m.set_f64("video-pan-x", -(x + f / 2.0 - 0.5));
        m.set_f64("video-pan-y", -(y + f / 2.0 - 0.5));
        ZOOMED = true;
    }
    app().inv_panel();
}

/// Follow the video area after the window moved or the layout changed (keeps the frame relative to the picture).
pub unsafe fn relayout() {
    if selecting() {
        place();
    }
}

unsafe fn end_drag() {
    let held = matches!(DRAG, Some(_));
    DRAG = None;
    if held && GetCapture() == HWND_SEL {
        ReleaseCapture();
    }
}

/// Cover the video window and draw the frame.
unsafe fn place() {
    let a = app();
    let mut vr = empty();
    GetWindowRect(a.video, &mut vr);
    if rw(&vr) <= 0 || rh(&vr) <= 0 {
        return;
    }
    SetWindowPos(HWND_SEL, HWND_TOP, vr.left, vr.top, rw(&vr), rh(&vr), SWP_NOACTIVATE | SWP_SHOWWINDOW);
    render();
}

/// The displayed picture inside a w x h video window (letterbox bars excluded).
unsafe fn picture(w: i32, h: i32) -> RECT {
    let a = app();
    if let Some(m) = a.m() {
        let g = |k: &str| m.get_str(&format!("osd-dimensions/{k}")).and_then(|s| s.parse::<f64>().ok());
        if let (Some(ow), Some(oh), Some(ml), Some(mr), Some(mt), Some(mb)) = (g("w"), g("h"), g("ml"), g("mr"), g("mt"), g("mb")) {
            if ow > 0.0 && oh > 0.0 && ml + mr < ow && mt + mb < oh {
                let (sx, sy) = (w as f64 / ow, h as f64 / oh);
                return rc((ml * sx).round() as i32, (mt * sy).round() as i32, w - (mr * sx).round() as i32, h - (mb * sy).round() as i32);
            }
        }
    }
    // fallback: fit the display size into the window
    let (vw, vh) = if a.dw > 0 && a.dh > 0 { (a.dw, a.dh) } else { (a.vw.max(1), a.vh.max(1)) };
    let ar = vw as f64 / vh as f64;
    let (pw, ph) = if w as f64 / h.max(1) as f64 > ar { ((h as f64 * ar).round() as i32, h) } else { (w, (w as f64 / ar).round() as i32) };
    rc((w - pw) / 2, (h - ph) / 2, (w - pw) / 2 + pw, (h - ph) / 2 + ph)
}

unsafe fn client_picture() -> RECT {
    let mut cr = empty();
    GetClientRect(HWND_SEL, &mut cr);
    picture(cr.right, cr.bottom)
}

fn sel_rect(d: &RECT) -> RECT {
    let (x, y, f) = unsafe { SEL };
    let (w, h) = (rw(d) as f64, rh(d) as f64);
    rc(
        d.left + (x * w).round() as i32,
        d.top + (y * h).round() as i32,
        d.left + ((x + f) * w).round() as i32,
        d.top + ((y + f) * h).round() as i32,
    )
}

fn handle() -> i32 {
    app().px(10)
}

/// Which corner (0 tl, 1 tr, 2 bl, 3 br) is under the point.
fn corner_at(s: &RECT, x: i32, y: i32) -> Option<usize> {
    let r = handle();
    [(s.left, s.top), (s.right, s.top), (s.left, s.bottom), (s.right, s.bottom)]
        .iter()
        .position(|&(cx, cy)| (x - cx).abs() <= r && (y - cy).abs() <= r)
}

/// Draw the dimmed surroundings, the clear area, its border and corner handles (per-pixel alpha).
unsafe fn render() {
    let mut wr = empty();
    GetWindowRect(HWND_SEL, &mut wr);
    let (w, h) = (rw(&wr), rh(&wr));
    if w <= 0 || h <= 0 {
        return;
    }
    let d = picture(w, h);
    let s = sel_rect(&d);
    let screen = GetDC(null_mut());
    let mem = CreateCompatibleDC(screen);
    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    let mut bits: *mut core::ffi::c_void = null_mut();
    let bmp = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bmp.is_null() || bits.is_null() {
        DeleteDC(mem);
        ReleaseDC(null_mut(), screen);
        return;
    }
    let old = SelectObject(mem, bmp as HGDIOBJ);
    let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
    // premultiplied ARGB; alpha 1 inside keeps the area clickable while showing the video
    const DIM: u32 = 0x8C00_0000;
    const CLEAR: u32 = 0x0100_0000;
    const WHITE: u32 = 0xFFFF_FFFF;
    const DARK: u32 = 0xFF00_0000;
    px.fill(DIM);
    let fillr = |px: &mut [u32], l: i32, t: i32, r: i32, b: i32, c: u32| {
        let (l, t, r, b) = (l.clamp(0, w), t.clamp(0, h), r.clamp(0, w), b.clamp(0, h));
        for y in t..b {
            px[(y * w + l) as usize..(y * w + r) as usize].fill(c);
        }
    };
    fillr(px, s.left, s.top, s.right, s.bottom, CLEAR);
    // border: dark outline around a white line so it shows on bright and dark pictures
    let k = app().k;
    let t = 2 * k;
    let ring = |px: &mut [u32], r: &RECT, th: i32, c: u32| {
        fillr(px, r.left, r.top, r.right, r.top + th, c);
        fillr(px, r.left, r.bottom - th, r.right, r.bottom, c);
        fillr(px, r.left, r.top, r.left + th, r.bottom, c);
        fillr(px, r.right - th, r.top, r.right, r.bottom, c);
    };
    ring(px, &rc(s.left - t - k, s.top - t - k, s.right + t + k, s.bottom + t + k), k, DARK);
    ring(px, &rc(s.left - t, s.top - t, s.right + t, s.bottom + t), t, WHITE);
    // corner handles
    let hs = app().px(6);
    for (cx, cy) in [(s.left, s.top), (s.right, s.top), (s.left, s.bottom), (s.right, s.bottom)] {
        fillr(px, cx - hs - k, cy - hs - k, cx + hs + k, cy + hs + k, DARK);
        fillr(px, cx - hs, cy - hs, cx + hs, cy + hs, WHITE);
    }
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    let src = POINT { x: 0, y: 0 };
    let dst = POINT { x: wr.left, y: wr.top };
    let size = SIZE { cx: w, cy: h };
    UpdateLayeredWindow(HWND_SEL, screen, &dst, &size, mem, &src, 0, &blend, ULW_ALPHA);
    SelectObject(mem, old);
    DeleteObject(bmp as HGDIOBJ);
    DeleteDC(mem);
    ReleaseDC(null_mut(), screen);
}

/// Grow / shrink the frame from a fixed corner (ax, ay) towards (u, v), keeping it square
/// in picture fractions (= the picture's aspect ratio) and inside the picture.
fn from_anchor(ax: f64, ay: f64, sx: f64, sy: f64, u: f64, v: f64) -> (f64, f64, f64) {
    let limit = (if sx > 0.0 { 1.0 - ax } else { ax }).min(if sy > 0.0 { 1.0 - ay } else { ay });
    let f = (sx * (u - ax)).max(sy * (v - ay)).max(MIN_F).min(limit.max(MIN_F));
    let x = if sx > 0.0 { ax } else { ax - f };
    let y = if sy > 0.0 { ay } else { ay - f };
    (x.clamp(0.0, 1.0 - f), y.clamp(0.0, 1.0 - f), f)
}

/// Resize around the centre (mouse wheel).
unsafe fn scale_by(k: f64) {
    let (x, y, f) = SEL;
    let nf = (f * k).clamp(MIN_F, 1.0);
    let (cx, cy) = (x + f / 2.0, y + f / 2.0);
    SEL = ((cx - nf / 2.0).clamp(0.0, 1.0 - nf), (cy - nf / 2.0).clamp(0.0, 1.0 - nf), nf);
    render();
}

pub unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let a = app();
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_SETCURSOR => {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            ScreenToClient(hwnd, &mut p);
            let s = sel_rect(&client_picture());
            let c = match (DRAG.map(|d| d.kind), corner_at(&s, p.x, p.y)) {
                (Some(Kind::Move), _) => IDC_SIZEALL,
                (Some(Kind::Resize { sx, sy, .. }), _) => if sx * sy > 0.0 { IDC_SIZENWSE } else { IDC_SIZENESW },
                (Some(Kind::New { .. }), _) => IDC_CROSS,
                (None, Some(0 | 3)) => IDC_SIZENWSE,
                (None, Some(_)) => IDC_SIZENESW,
                (None, None) if pt_in(&s, p.x, p.y) => IDC_SIZEALL,
                _ => IDC_CROSS,
            };
            SetCursor(LoadCursorW(null_mut(), c));
            1
        }
        WM_LBUTTONDOWN => {
            let (x, y) = (x_of(lp), y_of(lp));
            let d = client_picture();
            let s = sel_rect(&d);
            let (sx0, sy0, f) = SEL;
            let kind = match corner_at(&s, x, y) {
                Some(c) => {
                    let (sx, sy) = (if c & 1 == 1 { 1.0 } else { -1.0 }, if c & 2 == 2 { 1.0 } else { -1.0 });
                    let ax = if sx > 0.0 { sx0 } else { sx0 + f };
                    let ay = if sy > 0.0 { sy0 } else { sy0 + f };
                    Kind::Resize { ax, ay, sx, sy }
                }
                None if pt_in(&s, x, y) => Kind::Move,
                None => {
                    let u = ((x - d.left) as f64 / rw(&d).max(1) as f64).clamp(0.0, 1.0);
                    let v = ((y - d.top) as f64 / rh(&d).max(1) as f64).clamp(0.0, 1.0);
                    Kind::New { ax: u, ay: v }
                }
            };
            DRAG = Some(Drag { kind, x0: x, y0: y, start: SEL, moved: false });
            SetCapture(hwnd);
            0
        }
        WM_MOUSEMOVE => {
            let Some(mut g) = DRAG else { return 0 };
            let (x, y) = (x_of(lp), y_of(lp));
            if !g.moved && (x - g.x0).abs() + (y - g.y0).abs() <= a.px(3) {
                return 0;
            }
            g.moved = true;
            DRAG = Some(g);
            let d = client_picture();
            let (dw, dh) = (rw(&d).max(1) as f64, rh(&d).max(1) as f64);
            let u = (x - d.left) as f64 / dw;
            let v = (y - d.top) as f64 / dh;
            SEL = match g.kind {
                Kind::Move => {
                    let (sx, sy, f) = g.start;
                    let nx = sx + (x - g.x0) as f64 / dw;
                    let ny = sy + (y - g.y0) as f64 / dh;
                    (nx.clamp(0.0, 1.0 - f), ny.clamp(0.0, 1.0 - f), f)
                }
                Kind::Resize { ax, ay, sx, sy } => from_anchor(ax, ay, sx, sy, u, v),
                Kind::New { ax, ay } => {
                    let sx = if u >= ax { 1.0 } else { -1.0 };
                    let sy = if v >= ay { 1.0 } else { -1.0 };
                    from_anchor(ax, ay, sx, sy, u, v)
                }
            };
            render();
            0
        }
        WM_LBUTTONUP => {
            let g = DRAG;
            DRAG = None;
            if let Some(g) = g {
                ReleaseCapture();
                // a plain click inside the frame starts the zoomed playback
                if !g.moved && matches!(g.kind, Kind::Move) {
                    apply();
                }
            }
            0
        }
        WM_CAPTURECHANGED => {
            DRAG = None;
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xFFFF) as u16 as i16;
            scale_by(if delta > 0 { 1.0 / 1.1 } else { 1.1 });
            0
        }
        WM_RBUTTONUP => {
            a.show_context_menu();
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
