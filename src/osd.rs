//! Fullscreen on-screen bar: a semi-transparent seek bar plus an "exit fullscreen" button
//! that appears while the mouse is at the bottom of the video and fades away when it leaves.

use std::ptr::{null, null_mut};
use std::time::Instant;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::app::app;
use crate::gfx::*;
use crate::icons;
use crate::util::*;

pub const CLASS: &str = "AwayMPEG.FsBar";
const ALPHA: u8 = 170;

static mut HWND_BAR: HWND = null_mut();
/// exit button state: 0 up, 1 held with the mouse inside, 2 held with the mouse outside
static mut BTN_DOWN: u8 = 0;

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
    btn: RECT,
}

fn layout(w: i32, h: i32) -> L {
    let a = app();
    let p = |v| a.px(v);
    let bs = h - p(10);
    let btn = rc(w - p(8) - bs, (h - bs) / 2, w - p(8), (h - bs) / 2 + bs);
    let tw = p(150);
    let time = rc(p(10), 0, p(10) + tw, h);
    let cy = h / 2;
    let track = rc(time.right + p(8), cy - p(5), btn.left - p(14), cy + p(5));
    L { time, track, btn }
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
    let want = busy || (ours && a.modal == 0 && a.menu_open.is_none() && pt_in(&zone, cur.x, cur.y));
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

    // exit fullscreen button
    let down = BTN_DOWN == 1;
    fill(dc, &l.btn, FACE);
    if down {
        pressed(dc, &l.btn, k);
    } else {
        raised(dc, &l.btn, k);
    }
    let ik = (a.s * 1.6).floor().max(1.0) as i32;
    pixmap_center(dc, icons::EXIT_FULL, &l.btn, ik, true, if down { k } else { 0 });
    b.finish();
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
            if pt_in(&l.btn, x, y) {
                BTN_DOWN = 1;
                SetCapture(hwnd);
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
                BTN_DOWN = if pt_in(&l.btn, x, y) { 1 } else { 2 };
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
                BTN_DOWN = 0;
                ReleaseCapture();
                if pt_in(&l.btn, x, y) {
                    ShowWindow(hwnd, SW_HIDE);
                    a.toggle_fullscreen();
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
