//! GDI drawing helpers for the Windows 95 look: bevels, pixel glyphs, LCD fonts.
#![allow(dead_code)]
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::icons;
use crate::util::*;

pub const FACE: u32 = rgb(192, 192, 192);
pub const HILITE: u32 = rgb(255, 255, 255);
pub const LIGHT: u32 = rgb(223, 223, 223);
pub const SHADOW: u32 = rgb(128, 128, 128);
pub const DKSHADOW: u32 = rgb(64, 64, 64);
pub const BLACK: u32 = rgb(0, 0, 0);
pub const WHITE: u32 = rgb(255, 255, 255);
pub const NAVY: u32 = rgb(0, 0, 128);
pub const LCD_BG: u32 = rgb(0x08, 0x0F, 0x08);
pub const LCD_FG: u32 = rgb(0x66, 0xFF, 0x66);
pub const LCD_DIM: u32 = rgb(0x12, 0x26, 0x12);
pub const LCD_MID: u32 = rgb(0x1A, 0x4A, 0x1A);
pub const TIP_BG: u32 = rgb(255, 255, 225);

pub unsafe fn fill(hdc: HDC, r: &RECT, c: u32) {
    SetDCBrushColor(hdc, c);
    FillRect(hdc, r, GetStockObject(DC_BRUSH) as HBRUSH);
}
pub unsafe fn fillr(hdc: HDC, l: i32, t: i32, r: i32, b: i32, c: u32) {
    if r > l && b > t {
        fill(hdc, &rc(l, t, r, b), c);
    }
}
/// One ring of thickness k: top/left in `tl`, bottom/right in `br`.
pub unsafe fn ring(hdc: HDC, r: &RECT, tl: u32, br: u32, k: i32) {
    fillr(hdc, r.left, r.top, r.right - k, r.top + k, tl);
    fillr(hdc, r.left, r.top, r.left + k, r.bottom - k, tl);
    fillr(hdc, r.left, r.bottom - k, r.right, r.bottom, br);
    fillr(hdc, r.right - k, r.top, r.right, r.bottom, br);
}
pub unsafe fn bevel(hdc: HDC, r: &RECT, otl: u32, obr: u32, itl: u32, ibr: u32, k: i32) {
    ring(hdc, r, otl, obr, k);
    ring(hdc, &deflate(r, k), itl, ibr, k);
}
/// Raised button: white outer highlight, #404040 outer shadow.
pub unsafe fn raised(hdc: HDC, r: &RECT, k: i32) {
    bevel(hdc, r, HILITE, DKSHADOW, LIGHT, SHADOW, k);
}
/// Pressed button: highlight and shadow reversed.
pub unsafe fn pressed(hdc: HDC, r: &RECT, k: i32) {
    bevel(hdc, r, DKSHADOW, HILITE, SHADOW, LIGHT, k);
}
/// Sunken field (video area, LCD, edit boxes).
pub unsafe fn sunken(hdc: HDC, r: &RECT, k: i32) {
    bevel(hdc, r, SHADOW, HILITE, DKSHADOW, LIGHT, k);
}
/// Top-level window frame.
pub unsafe fn window_frame(hdc: HDC, r: &RECT, k: i32) {
    bevel(hdc, r, LIGHT, DKSHADOW, HILITE, SHADOW, k);
}
pub unsafe fn thin_sunken(hdc: HDC, r: &RECT, k: i32) {
    ring(hdc, r, SHADOW, HILITE, k);
}
pub unsafe fn thin_raised(hdc: HDC, r: &RECT, k: i32) {
    ring(hdc, r, HILITE, SHADOW, k);
}
pub unsafe fn etched_h(hdc: HDC, x1: i32, x2: i32, y: i32, k: i32) {
    fillr(hdc, x1, y, x2, y + k, SHADOW);
    fillr(hdc, x1, y + k, x2, y + 2 * k, HILITE);
}
pub unsafe fn etched_rect(hdc: HDC, r: &RECT, k: i32) {
    ring(hdc, &rc(r.left + k, r.top + k, r.right, r.bottom), HILITE, HILITE, k);
    ring(hdc, &rc(r.left, r.top, r.right - k, r.bottom - k), SHADOW, SHADOW, k);
}

static mut DITHER: HBRUSH = null_mut();
/// Win95 "toggled down" checkerboard of white and face color.
pub unsafe fn fill_dither(hdc: HDC, r: &RECT) {
    if DITHER.is_null() {
        let bits: [u16; 8] = [0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55];
        let bmp = CreateBitmap(8, 8, 1, 1, bits.as_ptr() as *const _);
        DITHER = CreatePatternBrush(bmp);
        DeleteObject(bmp);
    }
    SetTextColor(hdc, HILITE);
    SetBkColor(hdc, FACE);
    SetBrushOrgEx(hdc, 0, 0, null_mut());
    FillRect(hdc, r, DITHER);
}

pub unsafe fn text(hdc: HDC, s: &str, r: &RECT, fmt: u32, color: u32) {
    SetTextColor(hdc, color);
    SetBkMode(hdc, TRANSPARENT as _);
    let mut v = ws(s);
    if v.is_empty() {
        return;
    }
    let mut rr = *r;
    DrawTextW(hdc, v.as_mut_ptr(), v.len() as i32, &mut rr, fmt);
}
pub unsafe fn text_embossed(hdc: HDC, s: &str, r: &RECT, fmt: u32, k: i32) {
    text(hdc, s, &offset(r, k, k), fmt, HILITE);
    text(hdc, s, r, fmt, SHADOW);
}
/// Size of a single-line string (handles '&' mnemonic prefixes unless DT_NOPREFIX given).
pub unsafe fn text_size(hdc: HDC, s: &str, extra: u32) -> (i32, i32) {
    let mut v = ws(s);
    if v.is_empty() {
        v.push(b' ' as u16);
    }
    let mut r = rc(0, 0, 0, 0);
    DrawTextW(hdc, v.as_mut_ptr(), v.len() as i32, &mut r, DT_CALCRECT | DT_SINGLELINE | extra);
    (rw(&r), rh(&r))
}

pub fn pix_size(rows: &[&str]) -> (i32, i32) {
    (rows.iter().map(|r| r.len()).max().unwrap_or(0) as i32, rows.len() as i32)
}
/// Draw a one-colour pixmap ('#' pixels) at scale k.
pub unsafe fn pixmap(hdc: HDC, rows: &[&str], x: i32, y: i32, k: i32, color: u32) {
    for (j, row) in rows.iter().enumerate() {
        let b = row.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'#' {
                let s = i;
                while i < b.len() && b[i] == b'#' {
                    i += 1;
                }
                fillr(hdc, x + s as i32 * k, y + j as i32 * k, x + i as i32 * k, y + (j as i32 + 1) * k, color);
            } else {
                i += 1;
            }
        }
    }
}
/// Multi-colour pixmap using a palette function.
pub unsafe fn pixmap_c(hdc: HDC, rows: &[&str], x: i32, y: i32, k: i32, pal: &dyn Fn(u8) -> Option<u32>) {
    for (j, row) in rows.iter().enumerate() {
        for (i, ch) in row.bytes().enumerate() {
            if let Some(c) = pal(ch) {
                fillr(hdc, x + i as i32 * k, y + j as i32 * k, x + (i as i32 + 1) * k, y + (j as i32 + 1) * k, c);
            }
        }
    }
}
/// Pixmap centred in a rect; `enabled=false` draws the classic embossed disabled look.
pub unsafe fn pixmap_center(hdc: HDC, rows: &[&str], r: &RECT, k: i32, enabled: bool, dx: i32) {
    let (w, h) = pix_size(rows);
    let x = r.left + (rw(r) - w * k) / 2 + dx;
    let y = r.top + (rh(r) - h * k) / 2 + dx;
    if enabled {
        pixmap(hdc, rows, x, y, k, BLACK);
    } else {
        pixmap(hdc, rows, x + k, y + k, k, HILITE);
        pixmap(hdc, rows, x, y, k, SHADOW);
    }
}

/// Classic title bar. `btns` = (rect, glyph, pressed).
pub unsafe fn caption(hdc: HDC, r: &RECT, title: &str, active: bool, btns: &[(RECT, &[&str], bool)], k: i32, font: HFONT, icon: bool) {
    fill(hdc, r, if active { NAVY } else { SHADOW });
    let mut x = r.left + 2 * k;
    if icon {
        let ik = (rh(r) / 16).max(1).min(k.max(1));
        let iy = r.top + (rh(r) - 16 * ik) / 2;
        pixmap_c(hdc, icons::APP, x, iy, ik, &icons::app_color);
        x += 16 * ik + 3 * k;
    } else {
        x += k;
    }
    let right = btns.iter().map(|b| b.0.left).min().unwrap_or(r.right) - 2 * k;
    let old = SelectObject(hdc, font as HGDIOBJ);
    text(
        hdc,
        title,
        &rc(x, r.top, right, r.bottom),
        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        if active { WHITE } else { FACE },
    );
    SelectObject(hdc, old);
    for (br, glyph, down) in btns {
        fill(hdc, br, FACE);
        if *down {
            pressed(hdc, br, k);
        } else {
            raised(hdc, br, k);
        }
        let d = if *down { k } else { 0 };
        pixmap_center(hdc, glyph, br, k, true, d);
    }
}

// ---------------------------------------------------------------- LCD fonts

/// 5x7 dot-matrix glyphs (bit 4 = leftmost column).
pub fn glyph(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'A' => [0x0E, 0x11, 0x11, 0x11, 0x1F, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x11, 0x0A, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        ' ' => [0; 7],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C],
        ',' => [0, 0, 0, 0, 0x0C, 0x04, 0x08],
        '/' => [0x00, 0x01, 0x02, 0x04, 0x08, 0x10, 0x00],
        '-' => [0, 0, 0, 0x1F, 0, 0, 0],
        '+' => [0, 0x04, 0x04, 0x1F, 0x04, 0x04, 0],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        '>' => [0x08, 0x04, 0x02, 0x01, 0x02, 0x04, 0x08],
        '<' => [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '_' => [0, 0, 0, 0, 0, 0, 0x1F],
        '#' => [0x0A, 0x0A, 0x1F, 0x0A, 0x1F, 0x0A, 0x0A],
        '\u{1}' => [0x10, 0x18, 0x1C, 0x1E, 0x1C, 0x18, 0x10], // play
        '\u{2}' => [0x1B, 0x1B, 0x1B, 0x1B, 0x1B, 0x1B, 0x1B], // pause
        '\u{3}' => [0x00, 0x1F, 0x1F, 0x1F, 0x1F, 0x1F, 0x00], // stop
        '\u{4}' => [0x00, 0x14, 0x1A, 0x1D, 0x1A, 0x14, 0x00], // ff
        '\u{5}' => [0x00, 0x05, 0x0B, 0x17, 0x0B, 0x05, 0x00], // rew
        _ => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04],
    }
}
pub fn dot_width(s: &str, k: i32) -> i32 {
    let n = s.chars().count() as i32;
    if n == 0 { 0 } else { n * 6 * k - k }
}
/// Draw dot-matrix text; returns width.
pub unsafe fn dot_text(hdc: HDC, s: &str, x: i32, y: i32, k: i32, color: u32) -> i32 {
    let mut cx = x;
    for ch in s.chars() {
        let g = glyph(ch);
        for (j, row) in g.iter().enumerate() {
            let mut i = 0;
            while i < 5 {
                if row & (0x10 >> i) != 0 {
                    let s0 = i;
                    while i < 5 && row & (0x10 >> i) != 0 {
                        i += 1;
                    }
                    fillr(hdc, cx + s0 * k, y + j as i32 * k, cx + i * k, y + (j as i32 + 1) * k, color);
                } else {
                    i += 1;
                }
            }
        }
        cx += 6 * k;
    }
    dot_width(s, k)
}

const SEGS: [u8; 11] = [
    0b0111111, // 0  (bits: g f e d c b a)
    0b0000110, // 1
    0b1011011, // 2
    0b1001111, // 3
    0b1100110, // 4
    0b1101101, // 5
    0b1111101, // 6
    0b0000111, // 7
    0b1111111, // 8
    0b1101111, // 9
    0b1000000, // -
];

/// Seven-segment digit. `d`: 0..=9 digit, 10 dash, other = blank. Unlit segments drawn in `off`.
pub unsafe fn seg_digit(hdc: HDC, x: i32, y: i32, w: i32, h: i32, t: i32, d: u8, on: u32, off: u32) {
    let mid = y + (h - t) / 2;
    let rects = [
        rc(x + t, y, x + w - t, y + t),             // a
        rc(x + w - t, y + t, x + w, mid),           // b
        rc(x + w - t, mid + t, x + w, y + h - t),   // c
        rc(x + t, y + h - t, x + w - t, y + h),     // d
        rc(x, mid + t, x + t, y + h - t),           // e
        rc(x, y + t, x + t, mid),                   // f
        rc(x + t, mid, x + w - t, mid + t),         // g
    ];
    let bits = if (d as usize) < SEGS.len() { SEGS[d as usize] } else { 0 };
    for (i, r) in rects.iter().enumerate() {
        fill(hdc, r, if bits & (1 << i) != 0 { on } else { off });
    }
}
pub unsafe fn seg_colon(hdc: HDC, x: i32, y: i32, w: i32, h: i32, t: i32, on: u32) {
    let cx = x + (w - t) / 2;
    fillr(hdc, cx, y + h / 3 - t / 2, cx + t, y + h / 3 - t / 2 + t, on);
    fillr(hdc, cx, y + 2 * h / 3 - t / 2, cx + t, y + 2 * h / 3 - t / 2 + t, on);
}
/// Seven-segment string ("0-9", ':' and '-'); returns width.
pub unsafe fn seg_text(hdc: HDC, s: &str, x: i32, y: i32, dw: i32, dh: i32, t: i32, gap: i32, on: u32, off: u32) -> i32 {
    let cw = (t * 3).max(dw / 2);
    let mut cx = x;
    for ch in s.chars() {
        match ch {
            ':' => {
                seg_colon(hdc, cx, y, cw, dh, t, on);
                cx += cw + gap;
            }
            '0'..='9' => {
                seg_digit(hdc, cx, y, dw, dh, t, ch as u8 - b'0', on, off);
                cx += dw + gap;
            }
            '-' => {
                seg_digit(hdc, cx, y, dw, dh, t, 10, on, off);
                cx += dw + gap;
            }
            _ => {
                seg_digit(hdc, cx, y, dw, dh, t, 255, on, off);
                cx += dw + gap;
            }
        }
    }
    cx - x - gap
}
pub fn seg_width(s: &str, dw: i32, t: i32, gap: i32) -> i32 {
    let cw = (t * 3).max(dw / 2);
    let mut w = 0;
    for ch in s.chars() {
        w += if ch == ':' { cw } else { dw } + gap;
    }
    w - gap
}

// ---------------------------------------------------------------- buffering

pub struct Buf {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    target: HDC,
    w: i32,
    h: i32,
}
pub unsafe fn begin_buf(target: HDC, w: i32, h: i32) -> Buf {
    let dc = CreateCompatibleDC(target);
    let bmp = CreateCompatibleBitmap(target, w.max(1), h.max(1));
    let old = SelectObject(dc, bmp as HGDIOBJ);
    Buf { dc, bmp, old, target, w, h }
}
impl Buf {
    pub unsafe fn finish(self) {
        BitBlt(self.target, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY);
        SelectObject(self.dc, self.old);
        DeleteObject(self.bmp as HGDIOBJ);
        DeleteDC(self.dc);
    }
}

/// Build an HICON from the pixel-art app icon at the given scale.
pub unsafe fn make_app_icon(scale: i32) -> HICON {
    let size = 16 * scale;
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = size;
    bi.bmiHeader.biHeight = -size;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB as u32;
    let mut bits: *mut core::ffi::c_void = null_mut();
    let screen = GetDC(null_mut());
    let color = CreateDIBSection(screen, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    ReleaseDC(null_mut(), screen);
    let px = bits as *mut u32;
    for y in 0..size {
        for x in 0..size {
            let ch = icons::APP[(y / scale) as usize].as_bytes()[(x / scale) as usize];
            let v = match icons::app_color(ch) {
                Some(c) => {
                    let (r, g, b) = (c & 0xFF, (c >> 8) & 0xFF, (c >> 16) & 0xFF);
                    0xFF00_0000 | (r << 16) | (g << 8) | b
                }
                None => 0,
            };
            *px.add((y * size + x) as usize) = v;
        }
    }
    let mask_bits = vec![0u8; ((size + 15) / 16 * 2 * size) as usize];
    let mask = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr() as *const _);
    let ii = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
    let icon = CreateIconIndirect(&ii);
    DeleteObject(mask as HGDIOBJ);
    DeleteObject(color as HGDIOBJ);
    icon
}
