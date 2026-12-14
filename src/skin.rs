//! Window skins. "Classic" is the Windows 95 look drawn by `gfx`; "Blue" is the light blue
//! look (the default) shared with AwayMeetingTranslator (same palette as its `ui/style.css`): rounded,
//! anti-aliased shapes (GDI+) and single-colour SVG icons from `assets/icons`.
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{DrawIconEx, DI_NORMAL};

use crate::gfx::*;
use crate::util::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Skin {
    Classic,
    Blue,
}

impl Skin {
    pub fn key(self) -> &'static str {
        match self {
            Skin::Classic => "classic",
            Skin::Blue => "blue",
        }
    }
    pub fn from_key(s: &str) -> Skin {
        if s.eq_ignore_ascii_case("classic") { Skin::Classic } else { Skin::Blue }
    }
}

static BLUE: AtomicBool = AtomicBool::new(false);

pub fn set(s: Skin) {
    BLUE.store(s == Skin::Blue, Ordering::Relaxed)
}
pub fn blue() -> bool {
    BLUE.load(Ordering::Relaxed)
}
/// A size (or anything else) that differs between the two skins.
pub fn pick<T>(classic: T, blue_: T) -> T {
    if blue() { blue_ } else { classic }
}

// ---------------------------------------------------------------- palette

pub const BG: u32 = rgb(0xEE, 0xF5, 0xFF);
pub const CARD: u32 = rgb(0xFF, 0xFF, 0xFF);
pub const BAR: u32 = rgb(0xDC, 0xEB, 0xFF);
pub const CHIP: u32 = rgb(0xE6, 0xF0, 0xFF);
pub const HOVER: u32 = rgb(0xD5, 0xE7, 0xFC);
pub const DOWN: u32 = rgb(0xC2, 0xDA, 0xF6);
pub const LINE: u32 = rgb(0xB9, 0xD2, 0xEE);
pub const EDGE: u32 = rgb(0x8E, 0xAD, 0xD0);
pub const TEXT: u32 = rgb(0x16, 0x32, 0x4A);
pub const DIM: u32 = rgb(0x4F, 0x6F, 0x89);
pub const HEAD: u32 = rgb(0x31, 0x5B, 0x78);
pub const ACCENT: u32 = rgb(0x79, 0xAE, 0xEA);
pub const ACCENT_HOT: u32 = rgb(0x6A, 0xA3, 0xE4);
pub const STRONG: u32 = rgb(0x5B, 0x9F, 0xE5);
pub const ON_ACCENT: u32 = rgb(0x10, 0x2A, 0x43);
pub const DANGER: u32 = rgb(0xE4, 0x54, 0x68);
pub const LINK: u32 = rgb(0x1D, 0x6F, 0xD1);
pub const SELECT: u32 = rgb(0xCF, 0xE3, 0xFB);
pub const TRACK: u32 = rgb(0xC9, 0xDD, 0xF5);
pub const THUMB: u32 = rgb(0xB4, 0xCB, 0xE6);
pub const PANE_EDGE: u32 = rgb(0x2B, 0x3A, 0x55);
pub const OFF_BG: u32 = rgb(0xE9, 0xED, 0xF3);
pub const OFF_LINE: u32 = rgb(0xD7, 0xDE, 0xE8);
pub const OFF_TEXT: u32 = rgb(0xA9, 0xB3, 0xC0);

// ---------------------------------------------------------------- icons

pub mod ico {
    macro_rules! icons {
        ($($name:ident = $file:literal),* $(,)?) => {
            $(pub const $name: &str = include_str!(concat!("../assets/icons/", $file, ".svg"));)*
            #[cfg(test)]
            pub const ALL: &[(&str, &str)] = &[$(($file, $name)),*];
        };
    }
    icons! {
        OPEN = "open", PREV = "prev", PLAY = "play", PAUSE = "pause", STOP = "stop", NEXT = "next",
        SNAPSHOT = "snapshot", ZOOM = "zoom", SR = "super-resolution", FULL = "fullscreen",
        EXIT_FULL = "fullscreen-exit", EDIT = "edit", PLAYLIST = "playlist", VOLUME = "volume", MUTE = "mute",
        WIN_MIN = "win-min", WIN_MAX = "win-max", WIN_RESTORE = "win-restore", WIN_CLOSE = "win-close", PIN = "pin",
        CHECK = "check", ARROW_RIGHT = "arrow-right", ARROW_DOWN = "arrow-down", ARROW_UP = "arrow-up",
        MUSIC = "music-note",
    }
}

// ---------------------------------------------------------------- GDI+

pub unsafe fn init() {
    let mut token = 0usize;
    let mut input: GdiplusStartupInput = std::mem::zeroed();
    input.GdiplusVersion = 1;
    GdiplusStartup(&mut token, &input, null_mut());
}

/// Window corners: square for the classic skin, rounded (Windows 11) for the blue one.
pub unsafe fn corners(hwnd: HWND) {
    let pref: i32 = pick(1, 2); // DWMWCP_DONOTROUND / DWMWCP_ROUND
    DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &pref as *const i32 as _, 4);
}

fn argb(c: u32) -> u32 {
    0xFF00_0000 | ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)
}

/// An anti-aliased path drawn on an HDC; integer coordinates are pixel edges.
struct Shape {
    g: *mut GpGraphics,
    p: *mut GpPath,
}
impl Shape {
    unsafe fn new(dc: HDC, even_odd: bool) -> Shape {
        let mut s = Shape { g: null_mut(), p: null_mut() };
        GdipCreateFromHDC(dc, &mut s.g);
        GdipSetSmoothingMode(s.g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(s.g, PixelOffsetModeHalf);
        GdipCreatePath(if even_odd { FillModeAlternate } else { FillModeWinding }, &mut s.p);
        s
    }
    unsafe fn fill(&self, c: u32) {
        let mut b: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(argb(c), &mut b);
        GdipFillPath(self.g, b as *mut GpBrush, self.p);
        GdipDeleteBrush(b as *mut GpBrush);
    }
    unsafe fn stroke(&self, c: u32, w: f32) {
        let mut pen: *mut GpPen = null_mut();
        GdipCreatePen1(argb(c), w, UnitPixel, &mut pen);
        GdipDrawPath(self.g, pen, self.p);
        GdipDeletePen(pen);
    }
}
impl Drop for Shape {
    fn drop(&mut self) {
        unsafe {
            GdipDeletePath(self.p);
            GdipDeleteGraphics(self.g);
        }
    }
}

/// Rounded rectangle, filled and / or outlined (the outline stays inside `r`).
pub unsafe fn round(dc: HDC, r: &RECT, radius: i32, fill_: Option<u32>, line: Option<(u32, i32)>) {
    if is_empty(r) {
        return;
    }
    let lw = line.map(|l| l.1 as f32).unwrap_or(0.0);
    let (x, y) = (r.left as f32 + lw / 2.0, r.top as f32 + lw / 2.0);
    let (w, h) = (rw(r) as f32 - lw, rh(r) as f32 - lw);
    let d = (radius as f32 * 2.0 - lw).clamp(0.1, w.min(h).max(0.1));
    let s = Shape::new(dc, false);
    GdipAddPathArc(s.p, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(s.p, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(s.p, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(s.p, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(s.p);
    if let Some(c) = fill_ {
        s.fill(c);
    }
    if let Some((c, w)) = line {
        s.stroke(c, w as f32);
    }
}

pub unsafe fn circle(dc: HDC, cx: i32, cy: i32, d: i32, fill_: Option<u32>, line: Option<(u32, i32)>) {
    let r = rc(cx - d / 2, cy - d / 2, cx - d / 2 + d, cy - d / 2 + d);
    round(dc, &r, d, fill_, line);
}

/// Horizontal slider: rounded track, filled up to `x`, with a round handle there.
pub unsafe fn slider(dc: HDC, track: &RECT, x: i32, th: i32, knob: i32, k: i32, on: bool, held: bool) {
    let cy = (track.top + track.bottom) / 2;
    let t = rc(track.left, cy - th / 2, track.right, cy - th / 2 + th);
    round(dc, &t, th, Some(TRACK), None);
    if on {
        round(dc, &rc(t.left, t.top, x.min(t.right), t.bottom), th, Some(STRONG), None);
        circle(dc, x, cy, knob, Some(if held { STRONG } else { CARD }), Some((STRONG, 2 * k)));
    }
}

// ---------------------------------------------------------------- SVG icons

/// Value of an attribute inside one tag.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(i) = tag[from..].find(name) {
        let at = from + i;
        let rest = tag[at + name.len()..].trim_start();
        // a whole attribute name: "d" must not match "id"
        if tag[..at].ends_with(|c: char| c.is_whitespace()) {
            if let Some(v) = rest.strip_prefix('=') {
                let v = v.trim_start();
                let q = v.chars().next()?;
                if q == '"' || q == '\'' {
                    return v[1..].split(q).next();
                }
            }
        }
        from = at + name.len();
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

struct Scan<'a> {
    b: &'a [u8],
    i: usize,
}
impl Scan<'_> {
    fn skip(&mut self) {
        while self.i < self.b.len() && (self.b[self.i].is_ascii_whitespace() || self.b[self.i] == b',') {
            self.i += 1;
        }
    }
    fn letter(&mut self) -> Option<u8> {
        self.skip();
        let c = *self.b.get(self.i)?;
        if c.is_ascii_alphabetic() {
            self.i += 1;
            Some(c)
        } else {
            None
        }
    }
    fn num(&mut self) -> Option<f32> {
        self.skip();
        let s = self.i;
        let (mut dot, mut exp) = (false, false);
        while let Some(&c) = self.b.get(self.i) {
            match c {
                b'0'..=b'9' => {}
                b'+' | b'-' if self.i == s || matches!(self.b[self.i - 1], b'e' | b'E') => {}
                b'.' if !dot && !exp => dot = true,
                b'e' | b'E' if !exp && self.i > s => exp = true,
                _ => break,
            }
            self.i += 1;
        }
        std::str::from_utf8(&self.b[s..self.i]).ok()?.parse().ok()
    }
    /// Arc flags may be written without separators ("a1 1 0 01.5.5").
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = *self.b.get(self.i)?;
        self.i += 1;
        match c {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        }
    }
}

/// Parse SVG path data into absolute lines and cubic curves; stops at the first error.
fn parse_path(d: &str) -> Vec<Seg> {
    let mut v = Vec::new();
    path_into(d, &mut v);
    v
}
fn path_into(d: &str, v: &mut Vec<Seg>) -> Option<()> {
    let mut s = Scan { b: d.as_bytes(), i: 0 };
    let (mut x, mut y, mut sx, mut sy) = (0f32, 0f32, 0f32, 0f32);
    let mut cmd = s.letter()?;
    // control point of the previous curve, for the smooth commands
    let mut ctl: Option<(u8, f32, f32)> = None;
    loop {
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        let mut next_ctl = None;
        let op = cmd.to_ascii_uppercase();
        match op {
            b'Z' => {
                v.push(Seg::Close);
                (x, y) = (sx, sy);
            }
            b'M' => {
                (x, y) = (ox + s.num()?, oy + s.num()?);
                (sx, sy) = (x, y);
                v.push(Seg::Move(x, y));
                // further pairs are lines
                cmd = if rel { b'l' } else { b'L' };
            }
            b'L' | b'H' | b'V' => {
                if op != b'V' {
                    x = ox + s.num()?;
                }
                if op != b'H' {
                    y = oy + s.num()?;
                }
                v.push(Seg::Line(x, y));
            }
            b'C' | b'S' => {
                let (x1, y1) = if op == b'C' {
                    (ox + s.num()?, oy + s.num()?)
                } else {
                    match ctl {
                        Some((b'C', cx, cy)) => (2.0 * x - cx, 2.0 * y - cy),
                        _ => (x, y),
                    }
                };
                let (x2, y2) = (ox + s.num()?, oy + s.num()?);
                (x, y) = (ox + s.num()?, oy + s.num()?);
                v.push(Seg::Cubic(x1, y1, x2, y2, x, y));
                next_ctl = Some((b'C', x2, y2));
            }
            b'Q' | b'T' => {
                let (cx, cy) = if op == b'Q' {
                    (ox + s.num()?, oy + s.num()?)
                } else {
                    match ctl {
                        Some((b'Q', cx, cy)) => (2.0 * x - cx, 2.0 * y - cy),
                        _ => (x, y),
                    }
                };
                let (ex, ey) = (ox + s.num()?, oy + s.num()?);
                let f = 2.0 / 3.0;
                v.push(Seg::Cubic(x + f * (cx - x), y + f * (cy - y), ex + f * (cx - ex), ey + f * (cy - ey), ex, ey));
                (x, y) = (ex, ey);
                next_ctl = Some((b'Q', cx, cy));
            }
            b'A' => {
                let (rx, ry, rot) = (s.num()?, s.num()?, s.num()?);
                let (large, sweep) = (s.flag()?, s.flag()?);
                let (ex, ey) = (ox + s.num()?, oy + s.num()?);
                arc(v, x, y, rx, ry, rot, large, sweep, ex, ey);
                (x, y) = (ex, ey);
            }
            _ => return None,
        }
        ctl = next_ctl;
        s.skip();
        if s.i >= s.b.len() {
            return Some(());
        }
        if let Some(c) = s.letter() {
            cmd = c;
        } else if op == b'Z' {
            return None;
        }
    }
}

/// Elliptical arc as cubic curves (SVG 1.1 appendix F.6).
#[allow(clippy::too_many_arguments)]
fn arc(v: &mut Vec<Seg>, x0: f32, y0: f32, rx: f32, ry: f32, rot: f32, large: bool, sweep: bool, x: f32, y: f32) {
    let (mut rx, mut ry) = (rx.abs() as f64, ry.abs() as f64);
    let (x0, y0, x, y) = (x0 as f64, y0 as f64, x as f64, y as f64);
    if rx == 0.0 || ry == 0.0 || (x0 == x && y0 == y) {
        v.push(Seg::Line(x as f32, y as f32));
        return;
    }
    let (sp, cp) = (rot as f64).to_radians().sin_cos();
    let (dx, dy) = ((x0 - x) / 2.0, (y0 - y) / 2.0);
    let (px, py) = (cp * dx + sp * dy, -sp * dx + cp * dy);
    let l = (px / rx).powi(2) + (py / ry).powi(2);
    if l > 1.0 {
        rx *= l.sqrt();
        ry *= l.sqrt();
    }
    let den = (rx * py).powi(2) + (ry * px).powi(2);
    let mut co = (((rx * ry).powi(2) - den) / den).max(0.0).sqrt();
    if large == sweep {
        co = -co;
    }
    let (cxp, cyp) = (co * rx * py / ry, -co * ry * px / rx);
    let (cx, cy) = (cp * cxp - sp * cyp + (x0 + x) / 2.0, sp * cxp + cp * cyp + (y0 + y) / 2.0);
    let a0 = ((py - cyp) / ry).atan2((px - cxp) / rx);
    let a1 = ((-py - cyp) / ry).atan2((-px - cxp) / rx);
    let tau = std::f64::consts::TAU;
    let mut da = (a1 - a0).rem_euclid(tau);
    if !sweep {
        da -= tau;
    }
    let n = (da.abs() / (tau / 4.0)).ceil().max(1.0);
    let step = da / n;
    let h = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |ux: f64, uy: f64| ((cx + cp * rx * ux - sp * ry * uy) as f32, (cy + sp * rx * ux + cp * ry * uy) as f32);
    for i in 0..n as i32 {
        let (s0, c0) = (a0 + step * i as f64).sin_cos();
        let (s1, c1) = (a0 + step * (i + 1) as f64).sin_cos();
        let (p1, p2, p3) = (at(c0 - h * s0, s0 + h * c0), at(c1 + h * s1, s1 - h * c1), at(c1, s1));
        v.push(Seg::Cubic(p1.0, p1.1, p2.0, p2.1, p3.0, p3.1));
    }
}

/// Draw an SVG icon (`<path d>` shapes only) in one colour, `size` pixels, centred in `r`.
pub unsafe fn icon(dc: HDC, svg: &str, r: &RECT, size: i32, color: u32) {
    let vb: Vec<f32> = svg.split('<').find_map(|t| attr(t, "viewBox")).map(|v| v.split([' ', ',']).filter_map(|n| n.parse().ok()).collect()).unwrap_or_default();
    let (vx, vy, vw, vh) = if vb.len() == 4 { (vb[0], vb[1], vb[2], vb[3]) } else { (0.0, 0.0, 24.0, 24.0) };
    let f = size as f32 / vw.max(vh).max(0.01);
    let x0 = (r.left + (rw(r) - size) / 2) as f32 + (size as f32 - vw * f) / 2.0;
    let y0 = (r.top + (rh(r) - size) / 2) as f32 + (size as f32 - vh * f) / 2.0;
    let tx = |x: f32| x0 + (x - vx) * f;
    let ty = |y: f32| y0 + (y - vy) * f;
    for tag in svg.split('<').filter(|t| t.starts_with("path")) {
        // Material files carry an invisible bounding box path with fill="none"
        if attr(tag, "fill") == Some("none") {
            continue;
        }
        let Some(d) = attr(tag, "d") else { continue };
        let s = Shape::new(dc, attr(tag, "fill-rule") == Some("evenodd"));
        let (mut x, mut y, mut sx, mut sy) = (0.0, 0.0, 0.0, 0.0);
        for seg in parse_path(d) {
            match seg {
                Seg::Move(a, b) => {
                    GdipStartPathFigure(s.p);
                    (x, y, sx, sy) = (a, b, a, b);
                }
                Seg::Line(a, b) => {
                    GdipAddPathLine(s.p, tx(x), ty(y), tx(a), ty(b));
                    (x, y) = (a, b);
                }
                Seg::Cubic(a, b, c, d, e, g) => {
                    GdipAddPathBezier(s.p, tx(x), ty(y), tx(a), ty(b), tx(c), ty(d), tx(e), ty(g));
                    (x, y) = (e, g);
                }
                Seg::Close => {
                    GdipClosePathFigure(s.p);
                    (x, y) = (sx, sy);
                }
            }
        }
        s.fill(color);
    }
}

// ---------------------------------------------------------------- widgets

#[derive(Clone, Copy, Default)]
pub struct Btn {
    pub off: bool,
    pub hot: bool,
    pub down: bool,
    /// toggled on, or the default button of a dialog
    pub on: bool,
    pub focus: bool,
}

/// Button face; returns the colour for its text or icon.
pub unsafe fn button(dc: HDC, r: &RECT, radius: i32, k: i32, b: Btn) -> u32 {
    let (bg, line, fg) = match b {
        Btn { off: true, .. } => (OFF_BG, OFF_LINE, OFF_TEXT),
        Btn { on: true, .. } => {
            let c = if b.down { STRONG } else if b.hot { ACCENT_HOT } else { ACCENT };
            (c, c, ON_ACCENT)
        }
        Btn { down: true, .. } => (DOWN, EDGE, TEXT),
        Btn { hot: true, .. } => (HOVER, LINE, TEXT),
        _ => (CHIP, LINE, TEXT),
    };
    round(dc, r, radius, Some(bg), Some((if b.focus && !b.off { LINK } else { line }, k)));
    fg
}

/// Application icon, centred vertically at the left of `r`.
pub unsafe fn app_tile(dc: HDC, r: &RECT, size: i32) {
    DrawIconEx(dc, r.left, r.top + (rh(r) - size) / 2, app_icon(size), size, size, 0, null_mut(), DI_NORMAL);
}

/// Title bar; `btns` = (rect, icon, pressed, hovered, toggled).
pub unsafe fn caption(hdc: HDC, r: &RECT, title: &str, active: bool, btns: &[(RECT, &str, bool, bool, bool)], font: HFONT, tile: Option<i32>, pad: i32) {
    fill(hdc, r, BAR);
    let mut x = r.left + pad;
    if let Some(size) = tile {
        app_tile(hdc, &rc(x, r.top, r.right, r.bottom), size);
        x += size + pad;
    }
    let right = btns.iter().map(|b| b.0.left).min().unwrap_or(r.right) - pad / 2;
    let old = SelectObject(hdc, font as HGDIOBJ);
    text(hdc, title, &rc(x, r.top, right, r.bottom), DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX, if active { HEAD } else { OFF_TEXT });
    SelectObject(hdc, old);
    for (br, svg, down, hot, on) in btns {
        let close = *svg == ico::WIN_CLOSE;
        let bg = match (close, *down || *on, *hot) {
            (true, true, _) | (true, _, true) => Some(DANGER),
            (_, true, _) => Some(ACCENT),
            (_, _, true) => Some(DOWN),
            _ => None,
        };
        if bg.is_some() {
            round(hdc, br, rh(br) / 5, bg, None);
        }
        let fg = if close && bg.is_some() { CARD } else if active { TEXT } else { DIM };
        icon(hdc, svg, br, rh(br) * 3 / 5, fg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_file_parses() {
        for (name, svg) in ico::ALL {
            let paths: Vec<&str> = svg.split('<').filter(|t| t.starts_with("path")).filter_map(|t| attr(t, "d")).collect();
            assert!(!paths.is_empty(), "{name}: no <path d>");
            for d in paths {
                let mut v = Vec::new();
                assert!(path_into(d, &mut v).is_some(), "{name}: bad path data");
                for s in v {
                    if let Seg::Move(x, y) | Seg::Line(x, y) | Seg::Cubic(_, _, _, _, x, y) = s {
                        assert!((-0.1..=24.1).contains(&x) && (-0.1..=24.1).contains(&y), "{name}: point {x},{y} outside the box");
                    }
                }
            }
        }
    }

    #[test]
    fn compact_numbers_and_arcs() {
        assert_eq!(parse_path("M1.5.5-2-3z"), vec![Seg::Move(1.5, 0.5), Seg::Line(-2.0, -3.0), Seg::Close]);
        // half circle written with glued flags ends where it should and stays on the radius
        let v = parse_path("M0 0a1 1 0 012 0");
        let Some(Seg::Cubic(.., x, y)) = v.last() else { panic!() };
        assert!((x - 2.0).abs() < 1e-4 && y.abs() < 1e-4);
        let Seg::Cubic(.., mx, my) = v[1] else { panic!() };
        assert!((mx - 1.0).abs() < 1e-4 && (my + 1.0).abs() < 1e-4, "{mx},{my}");
    }

    #[test]
    fn skin_keys_round_trip() {
        for s in [Skin::Classic, Skin::Blue] {
            assert_eq!(Skin::from_key(s.key()), s);
        }
        assert_eq!(Skin::from_key("?"), Skin::Blue);
    }
}
