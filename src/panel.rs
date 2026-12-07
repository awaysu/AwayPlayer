//! The VCD-style control panel: LCD display, seek bar, buttons, volume slider + level meter.
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::app::{app, fmt_speed};
use crate::dialogs;
use crate::gfx::*;
use crate::i18n::tr;
use crate::icons;
use crate::util::*;

pub const CLASS: &str = "AwayMPEG.Panel";
pub const NBTN: usize = 9;
const B_OPEN: usize = 0;
const B_PREV: usize = 1;
const B_PLAY: usize = 2;
const B_PAUSE: usize = 3;
const B_STOP: usize = 4;
const B_NEXT: usize = 5;
const B_FULL: usize = 6;
const B_EDIT: usize = 7;
const B_LIST: usize = 8;

pub struct PL {
    pub lcd: RECT,
    pub seek: RECT,
    pub track: RECT,
    pub btns: [RECT; NBTN],
    pub spk: RECT,
    pub vtrack: RECT,
    pub vmeter: RECT,
    pub bottom: i32,
}

pub fn layout(w: i32) -> PL {
    let a = app();
    let p = |v: i32| a.px(v);
    let pad = p(4);
    let lcd = rc(pad, pad, w - pad, pad + p(44));
    let seek = rc(pad, lcd.bottom + p(4), w - pad, lcd.bottom + p(4) + p(18));
    let tcy = seek.top + rh(&seek) / 2;
    let track = rc(seek.left, tcy - p(5), seek.right, tcy - p(5) + p(10));
    let row = seek.bottom + p(4);
    let rowh = p(28);
    let bw = p(28);
    let bh = p(24);
    let gap = p(2);
    let by = row + (rowh - bh) / 2;
    let mut btns = [empty(); NBTN];
    let mut x = pad;
    for i in 0..NBTN {
        if i == B_PREV || i == B_FULL {
            x += p(8);
        }
        let (ww, yy, hh) = if i == B_PLAY { (p(40), row, rowh) } else { (bw, by, bh) };
        btns[i] = rc(x, yy, x + ww, yy + hh);
        x += ww;
        if i != B_OPEN && i != B_NEXT {
            x += gap;
        }
    }
    let last = btns[NBTN - 1].right;
    // volume group (right aligned)
    let vmeter = rc(w - pad - p(36), row + (rowh - p(18)) / 2, w - pad, row + (rowh - p(18)) / 2 + p(18));
    let mut vw = p(72);
    let min_left = last + p(12);
    let spk_w = p(20);
    let mut vleft = vmeter.left - p(6) - vw;
    if vleft - spk_w - p(4) < min_left {
        vw = (vmeter.left - p(6) - (min_left + spk_w + p(4))).max(0);
        vleft = vmeter.left - p(6) - vw;
    }
    let (spk, vtrack, vmeter) = if vw < p(30) {
        (empty(), empty(), empty())
    } else {
        let cy = row + rowh / 2;
        (rc(vleft - p(4) - spk_w, cy - p(9), vleft - p(4), cy + p(9)), rc(vleft, cy - p(9), vleft + vw, cy + p(9)), vmeter)
    };
    PL { lcd, seek, track, btns, spk, vtrack, vmeter, bottom: row + rowh + pad }
}

pub fn height() -> i32 {
    layout(1000).bottom
}

fn thumb_w() -> i32 {
    app().px(11)
}

fn seek_x(pl: &PL, t: f64, dur: f64) -> i32 {
    let tw = thumb_w();
    let x0 = pl.track.left + tw / 2;
    let x1 = pl.track.right - tw / 2;
    let f = if dur > 0.0 { (t / dur).clamp(0.0, 1.0) } else { 0.0 };
    x0 + ((x1 - x0) as f64 * f).round() as i32
}
fn seek_t(pl: &PL, x: i32, dur: f64) -> f64 {
    let tw = thumb_w();
    let x0 = pl.track.left + tw / 2;
    let x1 = pl.track.right - tw / 2;
    ((x - x0) as f64 / (x1 - x0).max(1) as f64).clamp(0.0, 1.0) * dur
}
fn panel_width() -> i32 {
    let mut r = empty();
    unsafe { GetClientRect(app().panel, &mut r) };
    r.right
}
/// Current seek thumb x (used to throttle repaints).
pub fn thumb_pos() -> i32 {
    let a = app();
    let pl = layout(panel_width());
    seek_x(&pl, a.time, a.dur)
}

fn vol_x(pl: &PL, v: f64) -> i32 {
    let tw = app().px(7);
    let x0 = pl.vtrack.left + tw / 2;
    let x1 = pl.vtrack.right - tw / 2;
    x0 + ((x1 - x0) as f64 * (v / 100.0).clamp(0.0, 1.0)).round() as i32
}
fn vol_v(pl: &PL, x: i32) -> f64 {
    let tw = app().px(7);
    let x0 = pl.vtrack.left + tw / 2;
    let x1 = pl.vtrack.right - tw / 2;
    ((x - x0) as f64 / (x1 - x0).max(1) as f64).clamp(0.0, 1.0) * 100.0
}

fn btn_icon(i: usize) -> &'static [&'static str] {
    match i {
        B_OPEN => icons::EJECT,
        B_PREV => icons::PREV,
        B_PLAY => icons::PLAY,
        B_PAUSE => icons::PAUSE,
        B_STOP => icons::STOP,
        B_NEXT => icons::NEXT,
        B_FULL => icons::FULL,
        B_LIST => icons::LIST,
        _ => icons::EDIT,
    }
}
pub fn btn_tip(i: usize) -> &'static str {
    match i {
        B_OPEN => tr("Open (Ctrl+O)", "開啟檔案 (Ctrl+O)"),
        B_PREV => tr("Previous (PgUp)", "上一個 (PgUp)"),
        B_PLAY => tr("Play (Space)", "播放 (Space)"),
        B_PAUSE => tr("Pause (Space)", "暫停 (Space)"),
        B_STOP => tr("Stop (S)", "停止 (S)"),
        B_NEXT => tr("Next (PgDn)", "下一個 (PgDn)"),
        B_FULL => tr("Fullscreen (Alt+Enter)", "全螢幕 (Alt+Enter)"),
        B_LIST => tr("Playlist (L)", "播放清單 (L)"),
        _ => tr("Edit Mode (coming soon)", "編輯模式 (尚未開放)"),
    }
}
fn btn_enabled(i: usize) -> bool {
    i != B_EDIT
}
fn btn_toggled(i: usize) -> bool {
    let a = app();
    match i {
        B_PLAY => a.loaded && !a.paused && !a.stopped && !a.eof,
        B_PAUSE => a.loaded && a.paused && !a.stopped && !a.eof,
        B_STOP => a.loaded && a.stopped,
        B_FULL => a.fullscreen,
        B_LIST => !a.playlist_wnd.is_null(),
        _ => false,
    }
}

unsafe fn click(i: usize) {
    let a = app();
    match i {
        B_OPEN => dialogs::open_file(),
        B_PREV => a.prev(),
        B_PLAY => a.play(),
        B_PAUSE => a.pause(),
        B_STOP => a.stop(),
        B_NEXT => a.next(),
        B_FULL => a.toggle_fullscreen(),
        B_LIST => crate::playlist::toggle(),
        _ => {}
    }
    a.inv_all();
}

unsafe fn paint(hdc: HDC, w: i32, h: i32) {
    let a = app();
    let k = a.k;
    let b = begin_buf(hdc, w, h);
    let dc = b.dc;
    fill(dc, &rc(0, 0, w, h), FACE);
    let pl = layout(w);
    if a.fullscreen {
        fillr(dc, 0, 0, w, k, HILITE);
    }
    paint_lcd(dc, &pl.lcd);

    // seek bar
    let tr_ = pl.track;
    sunken(dc, &tr_, k);
    let inner = deflate(&tr_, 2 * k);
    fill(dc, &inner, DKSHADOW);
    let shown_t = a.seek_drag.unwrap_or(a.time);
    let tx = seek_x(&pl, shown_t, a.dur);
    if a.loaded && a.dur > 0.0 {
        fillr(dc, inner.left, inner.top, tx.min(inner.right), inner.bottom, SHADOW);
        // tick marks every 10%
        for i in 1..10 {
            let x = seek_x(&pl, a.dur * i as f64 / 10.0, a.dur);
            fillr(dc, x, inner.bottom - 2 * k, x + k, inner.bottom, BLACK);
        }
    }
    let tw = thumb_w();
    let th = rh(&pl.seek);
    let thumb = rc(tx - tw / 2, pl.seek.top, tx - tw / 2 + tw, pl.seek.top + th);
    fill(dc, &thumb, FACE);
    if a.seek_drag.is_some() {
        pressed(dc, &thumb, k);
    } else {
        raised(dc, &thumb, k);
    }
    let gx = thumb.left + (tw - 2 * k) / 2;
    fillr(dc, gx, thumb.top + 4 * k, gx + k, thumb.bottom - 4 * k, SHADOW);
    fillr(dc, gx + k, thumb.top + 4 * k, gx + 2 * k, thumb.bottom - 4 * k, HILITE);

    // buttons
    let ik = (a.s * 1.6).floor().max(1.0) as i32;
    for i in 0..NBTN {
        let r = pl.btns[i];
        let down = a.p_pressed == Some(i) && a.p_inside;
        let tog = btn_toggled(i);
        if tog && !down {
            fill_dither(dc, &r);
        } else {
            fill(dc, &r, FACE);
        }
        if down || tog {
            pressed(dc, &r, k);
        } else {
            raised(dc, &r, k);
        }
        let d = if down || tog { k } else { 0 };
        pixmap_center(dc, btn_icon(i), &r, ik, btn_enabled(i), d);
    }

    // volume
    if !is_empty(&pl.vtrack) {
        pixmap_center(dc, if a.muted { icons::MUTE } else { icons::SPEAKER }, &pl.spk, (a.s * 1.6).floor().max(1.0) as i32, true, 0);
        let cy = pl.vtrack.top + rh(&pl.vtrack) / 2;
        let t = rc(pl.vtrack.left, cy - 2 * k, pl.vtrack.right, cy + 2 * k);
        sunken(dc, &t, k);
        fillr(dc, t.left + 2 * k, t.top + 2 * k, t.right - 2 * k, t.bottom - 2 * k, BLACK);
        let vx = vol_x(&pl, a.volume);
        let vtw = a.px(7);
        let vth = a.px(16);
        let vt = rc(vx - vtw / 2, cy - vth / 2, vx - vtw / 2 + vtw, cy - vth / 2 + vth);
        fill(dc, &vt, FACE);
        if a.vol_drag {
            pressed(dc, &vt, k);
        } else {
            raised(dc, &vt, k);
        }
        // level meter
        sunken(dc, &pl.vmeter, k);
        let mi = deflate(&pl.vmeter, 2 * k);
        fill(dc, &mi, LCD_BG);
        let n = 10;
        let pad = k;
        let bw = ((rw(&mi) - pad * 2 - (n - 1) * k) / n).max(1);
        let lit = if a.muted { 0 } else { ((a.volume + 5.0) / 10.0).floor() as i32 };
        let full_h = rh(&mi) - 2 * pad;
        for i in 0..n {
            let bh = (full_h * (i + 3) / (n + 2)).max(k);
            let x = mi.left + pad + i * (bw + k);
            let y = mi.bottom - pad - bh;
            fillr(dc, x, y, x + bw, mi.bottom - pad, if i < lit { LCD_FG } else { LCD_MID });
        }
    }
    b.finish();
}

unsafe fn paint_lcd(dc: HDC, r: &RECT) {
    let a = app();
    let k = a.k;
    sunken(dc, r, k);
    let inner = deflate(r, 2 * k);
    fill(dc, &inner, LCD_BG);
    let pad = a.px(5);
    let dk = a.s.round().max(1.0) as i32; // dot-matrix pixel size
    // big seven-segment time
    let dh = a.px(22);
    let dw = a.px(12);
    let t = a.px(2).max(2);
    let gap = a.px(2);
    let x = inner.left + pad;
    let y = inner.top + a.px(4);
    let shown = a.seek_drag.unwrap_or(a.time);
    let cur = if a.loaded { fmt_time(shown) } else { "--:--:--".to_string() };
    let wbig = seg_text(dc, &cur, x, y, dw, dh, t, gap, LCD_FG, LCD_DIM);
    // total time (small)
    let sdh = a.px(11);
    let sdw = a.px(6);
    let st = a.px(1).max(1);
    let sx = x + wbig + a.px(8);
    let sy = y + dh - sdh;
    let slash_y = y + dh - 7 * dk;
    dot_text(dc, "/", sx, slash_y, dk, LCD_FG);
    let total = if a.loaded && a.dur > 0.0 { fmt_time(a.dur) } else { "--:--:--".to_string() };
    seg_text(dc, &total, sx + 6 * dk + a.px(3), sy, sdw, sdh, st, a.px(1), LCD_FG, LCD_DIM);

    // status (top right)
    let status = if !a.loaded {
        if a.playlist.is_empty() { "NO DISC".to_string() } else { "\u{3} STOP".to_string() }
    } else if a.stopped {
        "\u{3} STOP".into()
    } else if a.eof {
        "\u{3} END".into()
    } else if a.paused {
        "\u{2} PAUSE".into()
    } else if a.speed > 1.01 {
        format!("\u{4} FF X{}", fmt_speed(a.speed))
    } else if a.speed < 0.99 {
        format!("\u{1} SLOW X{}", fmt_speed(a.speed))
    } else {
        "\u{1} PLAY".into()
    };
    let sk = dk;
    let sw = dot_width(&status, sk);
    let right = inner.right - pad;
    let st_y = y;
    dot_text(dc, &status, right - sw, st_y, sk, LCD_FG);
    // format badge (inverted)
    let fmt = a.fmt_name();
    if !fmt.is_empty() && a.loaded {
        let fw = dot_width(&fmt, sk);
        let bx1 = right - sw - a.px(8);
        let bx0 = bx1 - fw - 4 * sk;
        if bx0 > sx + a.px(70) {
            fillr(dc, bx0, st_y - 2 * sk, bx1, st_y + 9 * sk, LCD_FG);
            dot_text(dc, &fmt, bx0 + 2 * sk, st_y, sk, LCD_BG);
        }
    }
    // repeat / track indicator under status
    let mut ind = String::new();
    if let Some(c) = a.cur {
        if !a.playlist.is_empty() {
            ind = format!("TRK {:02}/{:02}", c + 1, a.playlist.len());
        }
    }
    if a.cfg.repeat {
        ind = format!("RPT  {ind}");
    }
    let row2 = inner.bottom - pad - 7 * dk + k;
    if !ind.is_empty() {
        let iw = dot_width(&ind, dk);
        dot_text(dc, &ind, right - iw, st_y + 10 * dk + a.px(1), dk, rgb(0x3A, 0x9A, 0x3A));
        let _ = iw;
    }
    // bottom row: info or message
    let left_txt = if a.loaded {
        let mut v = Vec::new();
        if a.vw > 0 && a.vh > 0 {
            v.push(format!("{}X{}", a.vw, a.vh));
        }
        if a.fps > 0.0 {
            v.push(format!("{:.2}FPS", a.fps).replace(".00", ""));
        }
        let vc = codec_short(&a.vcodec);
        if !vc.is_empty() {
            v.push(vc);
        }
        let ac = codec_short(&a.acodec);
        if !ac.is_empty() {
            v.push(ac);
        }
        v.join("  ")
    } else {
        "AWAYMPEG PLAYER".to_string()
    };
    let right_txt = match &a.lcd_msg {
        Some((m, t)) if t.elapsed() < Duration::from_millis(1800) => m.clone(),
        _ => {
            if a.muted {
                "MUTE".into()
            } else {
                format!("VOL {:03}", a.volume.round() as i64)
            }
        }
    };
    let rw_ = dot_width(&right_txt, dk);
    dot_text(dc, &right_txt, right - rw_, row2, dk, LCD_FG);
    // clip left text so it never overlaps the right text
    let max_left = right - rw_ - a.px(10) - (inner.left + pad);
    let mut lt = left_txt;
    while dot_width(&lt, dk) > max_left && !lt.is_empty() {
        lt.pop();
    }
    dot_text(dc, &lt, inner.left + pad, row2, dk, LCD_FG);
}

fn codec_short(c: &str) -> String {
    let c = c.to_ascii_uppercase();
    match c.as_str() {
        "MPEG1VIDEO" => "MPEG1".into(),
        "MPEG2VIDEO" => "MPEG2".into(),
        "MPEG4" => "MPEG4".into(),
        _ => c.chars().filter(|ch| ch.is_ascii_alphanumeric()).take(6).collect(),
    }
}

unsafe fn hit_btn(x: i32, y: i32) -> Option<usize> {
    let pl = layout(panel_width());
    pl.btns.iter().position(|r| pt_in(r, x, y))
}

pub unsafe extern "system" fn panel_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let a = app();
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut r = empty();
            GetClientRect(hwnd, &mut r);
            paint(hdc, r.right, r.bottom);
            EndPaint(hwnd, &ps);
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = (x_of(lp), y_of(lp));
            hide_tip();
            a.tip_btn = None;
            let pl = layout(panel_width());
            if let Some(i) = pl.btns.iter().position(|r| pt_in(r, x, y)) {
                if btn_enabled(i) {
                    a.p_pressed = Some(i);
                    a.p_inside = true;
                    SetCapture(hwnd);
                    a.inv_panel();
                }
            } else if pt_in(&rc(pl.seek.left, pl.seek.top - a.px(2), pl.seek.right, pl.seek.bottom + a.px(2)), x, y) {
                if a.loaded && a.dur > 0.0 {
                    let t = seek_t(&pl, x, a.dur);
                    a.seek_drag = Some(t);
                    a.seek_abs(t, false);
                    a.last_seek = Instant::now();
                    SetCapture(hwnd);
                    a.inv_panel();
                }
            } else if !is_empty(&pl.spk) && pt_in(&pl.spk, x, y) {
                a.toggle_mute();
            } else if !is_empty(&pl.vtrack) && (pt_in(&pl.vtrack, x, y) || pt_in(&pl.vmeter, x, y)) {
                a.vol_drag = true;
                SetCapture(hwnd);
                if pt_in(&pl.vmeter, x, y) {
                    let f = (x - pl.vmeter.left) as f64 / rw(&pl.vmeter).max(1) as f64;
                    a.set_volume((f * 10.0).ceil() * 10.0);
                } else {
                    a.set_volume(vol_v(&pl, x));
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = (x_of(lp), y_of(lp));
            let pl = layout(panel_width());
            if let Some(i) = a.p_pressed {
                let inside = pt_in(&pl.btns[i], x, y);
                if inside != a.p_inside {
                    a.p_inside = inside;
                    a.inv_panel();
                }
            } else if a.seek_drag.is_some() {
                let t = seek_t(&pl, x, a.dur);
                a.seek_drag = Some(t);
                if a.last_seek.elapsed() >= Duration::from_millis(60) {
                    a.seek_abs(t, false);
                    a.last_seek = Instant::now();
                }
                a.inv_panel();
            } else if a.vol_drag {
                a.set_volume(vol_v(&pl, x));
            } else {
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut tme);
                let hb = pl.btns.iter().position(|r| pt_in(r, x, y));
                if hb != a.tip_btn {
                    hide_tip();
                    a.tip_btn = hb;
                    a.tip_since = Instant::now();
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = (x_of(lp), y_of(lp));
            if let Some(i) = a.p_pressed.take() {
                ReleaseCapture();
                let pl = layout(panel_width());
                a.inv_panel();
                if pt_in(&pl.btns[i], x, y) {
                    click(i);
                }
            } else if let Some(t) = a.seek_drag.take() {
                ReleaseCapture();
                a.seek_abs(t, true);
                a.time = t;
                a.inv_panel();
            } else if a.vol_drag {
                a.vol_drag = false;
                ReleaseCapture();
                a.inv_panel();
            }
            0
        }
        WM_CAPTURECHANGED => {
            if a.p_pressed.take().is_some() || a.vol_drag {
                a.vol_drag = false;
                a.inv_panel();
            }
            if let Some(t) = a.seek_drag.take() {
                a.seek_abs(t, true);
                a.inv_panel();
            }
            0
        }
        WM_MOUSELEAVE => {
            a.tip_btn = None;
            hide_tip();
            0
        }
        WM_RBUTTONUP => {
            a.show_context_menu();
            0
        }
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
            1
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn hide_tip() {
    let a = app();
    if a.tip_shown {
        ShowWindow(a.tip, SW_HIDE);
        a.tip_shown = false;
    }
}

/// Called from the 100 ms UI timer: shows the classic yellow tooltip after a short hover.
pub unsafe fn tooltip_tick(cur: POINT) {
    let a = app();
    let Some(i) = a.tip_btn else {
        hide_tip();
        return;
    };
    let mut p = cur;
    ScreenToClient(a.panel, &mut p);
    if hit_btn(p.x, p.y) != Some(i) || a.p_pressed.is_some() || IsWindowVisible(a.panel) == 0 {
        hide_tip();
        return;
    }
    let el = a.tip_since.elapsed();
    if !a.tip_shown && el > Duration::from_millis(550) && el < Duration::from_millis(6000) {
        a.tip_text = btn_tip(i).to_string();
        let dc = GetDC(a.tip);
        let old = SelectObject(dc, a.font as HGDIOBJ);
        let (tw, th) = text_size(dc, &a.tip_text, DT_NOPREFIX);
        SelectObject(dc, old);
        ReleaseDC(a.tip, dc);
        let w = tw + a.px(8);
        let h = th + a.px(4);
        SetWindowPos(a.tip, HWND_TOPMOST, cur.x, cur.y + a.px(20), w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        InvalidateRect(a.tip, null(), 0);
        a.tip_shown = true;
    } else if a.tip_shown && el >= Duration::from_millis(6000) {
        hide_tip();
    }
}

pub unsafe extern "system" fn tip_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_PAINT => {
            let a = app();
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut r = empty();
            GetClientRect(hwnd, &mut r);
            fill(hdc, &r, TIP_BG);
            ring(hdc, &r, BLACK, BLACK, 1);
            let old = SelectObject(hdc, a.font as HGDIOBJ);
            text(hdc, &a.tip_text, &r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX, BLACK);
            SelectObject(hdc, old);
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
