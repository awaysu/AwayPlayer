//! Fullscreen on-screen bar: a semi-transparent seek bar plus snapshot / zoom / super
//! resolution / "exit fullscreen" buttons and a play/pause button that appear while the mouse is at the bottom of the video and fades away when it leaves.

use std::ptr::{null, null_mut};
use std::time::Instant;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::app::app;
use crate::gfx::*;
use crate::icons;
use crate::skin;
use crate::util::*;

pub const CLASS: &str = "AwayMPEG.FsBar";
const ALPHA: u8 = 170;

static mut HWND_BAR: HWND = null_mut();
/// held button: 0 none, else one of the BTN_* ids
static mut BTN_DOWN: u8 = 0;
/// the held button is under the mouse
static mut BTN_INSIDE: bool = false;
const BTN_SNAP: u8 = 1;
const BTN_ZOOM: u8 = 2;
const BTN_SR: u8 = 3;
const BTN_EXIT: u8 = 4;
/// play / pause, at the left end of the bar
const BTN_PLAY: u8 = 5;
const NBTN: usize = 5;

/// something is playing (the play/pause button shows "pause")
fn playing() -> bool {
    let a = app();
    a.loaded && !a.paused && !a.stopped && !a.eof
}

pub unsafe fn create(owner: HWND, hinst: HINSTANCE) {
    HWND_BAR = CreateWindowExW(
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
    SetLayeredWindowAttributes(HWND_BAR, 0, ALPHA, LWA_ALPHA);
    windows_sys::Win32::UI::Input::Ime::ImmAssociateContextEx(HWND_BAR, null_mut(), 0);
}

fn bar_h() -> i32 {
    app().px(40)
}

struct L {
    time: RECT,
    track: RECT,
    /// snapshot, zoom, super resolution, exit fullscreen (left to right, at the right end),
    /// then play/pause (at the left end)
    btns: [RECT; NBTN],
}

impl L {
    fn hit(&self, x: i32, y: i32) -> u8 {
        self.btns.iter().position(|r| pt_in(r, x, y)).map(|i| i as u8 + 1).unwrap_or(0)
    }
    fn rect(&self, id: u8) -> &RECT {
        &self.btns[id as usize - 1]
    }
}

fn btn_icon(id: u8) -> &'static [&'static str] {
    match id {
        BTN_SNAP => icons::CAMERA,
        BTN_ZOOM => icons::ZOOM,
        BTN_SR => icons::SR,
        BTN_PLAY if playing() => icons::PAUSE,
        BTN_PLAY => icons::PLAY,
        _ => icons::EXIT_FULL,
    }
}

fn btn_enabled(id: u8) -> bool {
    match id {
        BTN_SNAP => crate::zoom::available(),
        BTN_ZOOM => crate::zoom::available() || crate::zoom::active(),
        BTN_PLAY => app().loaded,
        _ => true,
    }
}

/// zoom and super resolution stay pressed while they are on
fn btn_on(id: u8) -> bool {
    match id {
        BTN_ZOOM => crate::zoom::active(),
        BTN_SR => app().cfg.super_res,
        _ => false,
    }
}

fn layout(w: i32, h: i32) -> L {
    let a = app();
    let p = |v| a.px(v);
    let bs = h - p(10);
    let top = (h - bs) / 2;
    let mut btns = [empty(); NBTN];
    let mut right = w - p(8);
    for i in (0..4).rev() {
        btns[i] = rc(right - bs, top, right, top + bs);
        // a wider gap separates "exit fullscreen" from the other three
        right = btns[i].left - if i == BTN_EXIT as usize - 1 { p(10) } else { p(4) };
    }
    btns[BTN_PLAY as usize - 1] = rc(p(8), top, p(8) + bs, top + bs);
    let tw = p(150);
    let tl = p(8) + bs + p(10);
    let time = rc(tl, 0, tl + tw, h);
    let cy = h / 2;
    let track = rc(time.right + p(8), cy - p(5), btns[0].left - p(14), cy + p(5));
    L { time, track, btns }
}

fn thumb_w() -> i32 {
    app().px(10)
}

fn x_of_t(l: &L, t: f64, dur: f64) -> i32 {
    let tw = thumb_w();
    let (x0, x1) = (l.track.left + tw / 2, l.track.right - tw / 2);
    let f = if dur > 0.0 { (t / dur).clamp(0.0, 1.0) } else { 0.0 };
    x0 + ((x1 - x0) as f64 * f).round() as i32
}

fn t_of_x(l: &L, x: i32, dur: f64) -> f64 {
    let tw = thumb_w();
    let (x0, x1) = (l.track.left + tw / 2, l.track.right - tw / 2);
    ((x - x0) as f64 / (x1 - x0).max(1) as f64).clamp(0.0, 1.0) * dur
}

unsafe fn client_layout(hwnd: HWND) -> L {
    let mut r = empty();
    GetClientRect(hwnd, &mut r);
    layout(r.right, r.bottom)
}

pub fn visible() -> bool {
    unsafe { !HWND_BAR.is_null() && IsWindowVisible(HWND_BAR) != 0 }
}

/// Called from the UI timer: show the bar while the mouse is at the bottom of the fullscreen video.
pub unsafe fn update(cur: POINT) {
    let a = app();
    if HWND_BAR.is_null() {
        return;
    }
    let busy = BTN_DOWN != 0 || (a.seek_drag.is_some() && GetCapture() == HWND_BAR);
    if !a.fullscreen {
        if visible() {
            ShowWindow(HWND_BAR, SW_HIDE);
        }
        return;
    }
    // video rect in screen coordinates
    let l = a.layout();
    let mut p1 = POINT { x: l.video.left, y: l.video.top };
    let mut p2 = POINT { x: l.video.right, y: l.video.bottom };
    ClientToScreen(a.hwnd, &mut p1);
    ClientToScreen(a.hwnd, &mut p2);
    let h = bar_h();
    let bar = rc(p1.x, p2.y - h, p2.x, p2.y);
    let fg = GetForegroundWindow();
    let ours = fg == a.hwnd || (!fg.is_null() && fg == a.playlist_wnd);
    let zone = rc(bar.left, bar.top - a.px(12), bar.right, bar.bottom);
    let want = busy || (!crate::zoom::dragging() && ours && a.modal == 0 && a.menu_open.is_none() && pt_in(&zone, cur.x, cur.y));
    if want {
        SetWindowPos(HWND_BAR, HWND_TOP, bar.left, bar.top, rw(&bar), h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        InvalidateRect(HWND_BAR, null(), 0);
    } else if visible() {
        ShowWindow(HWND_BAR, SW_HIDE);
    }
}

unsafe fn paint(hwnd: HWND, hdc: HDC) {
    let a = app();
    let k = a.k;
    let mut cr = empty();
    GetClientRect(hwnd, &mut cr);
    let b = begin_buf(hdc, cr.right, cr.bottom);
    let dc = b.dc;
    let l = layout(cr.right, cr.bottom);
    if skin::blue() {
        paint_blue(dc, &cr, &l);
        b.finish();
        return;
    }
    fill(dc, &cr, rgb(16, 16, 16));
    fillr(dc, 0, 0, cr.right, k, rgb(90, 90, 90));

    // time
    let shown = a.seek_drag.unwrap_or(a.time);
    let old = SelectObject(dc, a.font_bold as HGDIOBJ);
    let s = if a.loaded { format!("{} / {}", fmt_time(shown), fmt_time(a.dur)) } else { "--:--:-- / --:--:--".to_string() };
    text(dc, &s, &l.time, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX, rgb(0x66, 0xFF, 0x66));
    SelectObject(dc, old);

    // seek track
    let tr = l.track;
    sunken(dc, &tr, k);
    let inner = deflate(&tr, 2 * k);
    fill(dc, &inner, BLACK);
    let tx = x_of_t(&l, shown, a.dur);
    if a.loaded && a.dur > 0.0 {
        fillr(dc, inner.left, inner.top, tx.min(inner.right), inner.bottom, rgb(0x3C, 0xB4, 0x3C));
        let tw = thumb_w();
        let thumb = rc(tx - tw / 2, tr.top - a.px(5), tx - tw / 2 + tw, tr.bottom + a.px(5));
        fill(dc, &thumb, FACE);
        if a.seek_drag.is_some() {
            pressed(dc, &thumb, k);
        } else {
            raised(dc, &thumb, k);
        }
    }

    // buttons
    let ik = (a.s * 1.6).floor().max(1.0) as i32;
    for id in 1..=NBTN as u8 {
        let r = l.rect(id);
        let held = BTN_DOWN == id && BTN_INSIDE;
        let down = held || btn_on(id);
        fill(dc, r, FACE);
        if down {
            pressed(dc, r, k);
        } else {
            raised(dc, r, k);
        }
        pixmap_center(dc, btn_icon(id), r, ik, btn_enabled(id), if down { k } else { 0 });
    }
    b.finish();
}

unsafe fn paint_blue(dc: HDC, cr: &RECT, l: &L) {
    let a = app();
    let k = a.k;
    fill(dc, cr, skin::TEXT);
    let shown = a.seek_drag.unwrap_or(a.time);
    let old = SelectObject(dc, a.font_bold as HGDIOBJ);
    let s = if a.loaded { format!("{} / {}", fmt_time(shown), fmt_time(a.dur)) } else { "--:--:-- / --:--:--".to_string() };
    text(dc, &s, &l.time, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX, WHITE);
    SelectObject(dc, old);
    skin::slider(dc, &l.track, x_of_t(l, shown, a.dur), a.px(6), a.px(14), k, a.loaded && a.dur > 0.0, a.seek_drag.is_some());
    for id in 1..=NBTN as u8 {
        let svg = match id {
            BTN_PLAY if playing() => skin::ico::PAUSE,
            BTN_PLAY => skin::ico::PLAY,
            BTN_SNAP => skin::ico::SNAPSHOT,
            BTN_ZOOM => skin::ico::ZOOM,
            BTN_SR => skin::ico::SR,
            _ => skin::ico::EXIT_FULL,
        };
        let r = l.rect(id);
        let st = skin::Btn { off: !btn_enabled(id), down: BTN_DOWN == id && BTN_INSIDE, on: btn_on(id), ..Default::default() };
        let fg = skin::button(dc, r, a.px(7), k, st);
        skin::icon(dc, svg, r, a.px(20), fg);
    }
}

pub unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let a = app();
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint(hwnd, hdc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
            1
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = (x_of(lp), y_of(lp));
            let l = client_layout(hwnd);
            let id = l.hit(x, y);
            if id != 0 {
                if btn_enabled(id) {
                    BTN_DOWN = id;
                    BTN_INSIDE = true;
                    SetCapture(hwnd);
                }
            } else if x >= l.track.left - a.px(4) && x <= l.track.right + a.px(4) && a.loaded && a.dur > 0.0 {
                let t = t_of_x(&l, x, a.dur);
                a.seek_drag = Some(t);
                a.seek_abs(t, false);
                a.last_seek = Instant::now();
                SetCapture(hwnd);
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = (x_of(lp), y_of(lp));
            let l = client_layout(hwnd);
            if BTN_DOWN != 0 {
                BTN_INSIDE = pt_in(l.rect(BTN_DOWN), x, y);
                InvalidateRect(hwnd, null(), 0);
            } else if a.seek_drag.is_some() && GetCapture() == hwnd {
                let t = t_of_x(&l, x, a.dur);
                a.seek_drag = Some(t);
                if a.last_seek.elapsed().as_millis() > 80 {
                    a.seek_abs(t, false);
                    a.last_seek = Instant::now();
                }
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = (x_of(lp), y_of(lp));
            let l = client_layout(hwnd);
            if BTN_DOWN != 0 {
                let id = BTN_DOWN;
                BTN_DOWN = 0;
                ReleaseCapture();
                if pt_in(l.rect(id), x, y) {
                    match id {
                        BTN_SNAP => crate::dialogs::snapshot(),
                        BTN_ZOOM => crate::zoom::toggle(),
                        BTN_SR => crate::sr::toggle(),
                        BTN_PLAY => a.play_pause(),
                        _ => {
                            ShowWindow(hwnd, SW_HIDE);
                            a.toggle_fullscreen();
                        }
                    }
                }
            } else if let Some(t) = a.seek_drag.take() {
                ReleaseCapture();
                a.seek_abs(t, true);
                a.time = t;
                a.inv_panel();
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_CAPTURECHANGED => {
            BTN_DOWN = 0;
            if GetCapture() != hwnd {
                if let Some(t) = a.seek_drag.take() {
                    a.seek_abs(t, true);
                }
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_RBUTTONUP => {
            a.show_context_menu();
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
