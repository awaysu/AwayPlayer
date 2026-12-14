//! Custom-drawn Windows 95 style popup menus with a modal tracking loop
//! (so Windows 11 never substitutes its rounded modern menus).
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::app::app;
use crate::gfx::*;
use crate::icons;
use crate::skin;
use crate::util::*;

#[derive(Clone)]
pub enum MItem {
    Cmd { text: String, key: String, id: u32, check: bool, radio: bool, enabled: bool },
    Sub { text: String, items: Vec<MItem>, enabled: bool },
    Sep,
    Label(String),
}

impl MItem {
    pub fn cmd(t: &str, key: &str, id: u32) -> MItem {
        MItem::Cmd { text: t.into(), key: key.into(), id, check: false, radio: false, enabled: true }
    }
    pub fn sub(t: &str, items: Vec<MItem>) -> MItem {
        let enabled = !items.is_empty();
        MItem::Sub { text: t.into(), items, enabled }
    }
    pub fn check(mut self, b: bool) -> MItem {
        if let MItem::Cmd { check, .. } = &mut self {
            *check = b;
        }
        self
    }
    pub fn radio(mut self, b: bool) -> MItem {
        if let MItem::Cmd { check, radio, .. } = &mut self {
            *check = b;
            *radio = true;
        }
        self
    }
    pub fn enabled(mut self, b: bool) -> MItem {
        match &mut self {
            MItem::Cmd { enabled, .. } | MItem::Sub { enabled, .. } => *enabled = b,
            _ => {}
        }
        self
    }
    fn selectable(&self) -> bool {
        matches!(self, MItem::Cmd { .. } | MItem::Sub { .. })
    }
    fn text(&self) -> &str {
        match self {
            MItem::Cmd { text, .. } | MItem::Sub { text, .. } => text,
            MItem::Label(t) => t,
            MItem::Sep => "",
        }
    }
}

fn mnemonic(t: &str) -> Option<char> {
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        if c == '&' {
            match it.next() {
                Some('&') | None => continue,
                Some(m) => return Some(m.to_ascii_lowercase()),
            }
        }
    }
    None
}

struct Level {
    items: Vec<MItem>,
    hwnd: HWND,
    rect: RECT, // screen
    rows: Vec<RECT>, // client
    sel: Option<usize>,
    key_x: i32,
}

struct Session {
    levels: Vec<Level>,
    bar: Option<usize>,
    bar_rects: Vec<RECT>,
    result: Option<u32>,
    done: bool,
    owner: HWND,
}

static mut SESS: *mut Session = null_mut();
pub const CLASS: &str = "AwayMPEG.Menu";

pub unsafe fn register(hinst: HINSTANCE) {
    let cls = wz(CLASS);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_SAVEBITS,
        lpfnWndProc: Some(popup_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: null_mut(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: cls.as_ptr(),
        hIconSm: null_mut(),
    };
    RegisterClassExW(&wc);
}

fn metrics() -> (i32, i32, i32, i32, i32) {
    let a = app();
    let k = a.k;
    if skin::blue() {
        return (a.px(5), a.px(24).max(a.text_h + a.px(8)), a.px(9), a.px(28), a.px(22));
    }
    let border = 3 * k;
    let item_h = a.px(18).max(a.text_h + a.px(5));
    let sep_h = a.px(8);
    let left = a.px(18);
    let right = a.px(18);
    (border, item_h, sep_h, left, right)
}

unsafe fn monitor_work(x: i32, y: i32) -> RECT {
    let hm = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(hm, &mut mi);
    mi.rcWork
}

/// Create and show a popup level. (x, y) preferred top-left; alt_x / alt_y used when it would not fit.
unsafe fn open_level(s: &mut Session, items: Vec<MItem>, x: i32, y: i32, alt_x: i32, alt_y: i32, select_first: bool) {
    let a = app();
    let (border, item_h, sep_h, left, right) = metrics();
    let dc = GetDC(null_mut());
    let old = SelectObject(dc, a.font as HGDIOBJ);
    let mut tw = 0;
    let mut kw = 0;
    for it in &items {
        tw = tw.max(text_size(dc, it.text(), 0).0);
        if let MItem::Cmd { key, .. } = it {
            if !key.is_empty() {
                kw = kw.max(text_size(dc, key, DT_NOPREFIX).0);
            }
        }
    }
    SelectObject(dc, old);
    ReleaseDC(null_mut(), dc);
    let gap = if kw > 0 { a.px(24) } else { 0 };
    let w = border * 2 + left + tw + gap + kw + right;
    let mut rows = Vec::new();
    let mut cy = border;
    for it in &items {
        let h = if matches!(it, MItem::Sep) { sep_h } else { item_h };
        rows.push(rc(border, cy, w - border, cy + h));
        cy += h;
    }
    let h = cy + border;
    let work = monitor_work(x, y);
    let mut px_ = x;
    let mut py = y;
    if px_ + w > work.right {
        px_ = if alt_x != i32::MIN { alt_x - w } else { work.right - w };
    }
    if py + h > work.bottom {
        py = if alt_y != i32::MIN { alt_y - h } else { work.bottom - h };
    }
    px_ = px_.max(work.left);
    py = py.max(work.top);
    let cls = wz(CLASS);
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
        cls.as_ptr(),
        null(),
        WS_POPUP,
        px_,
        py,
        w,
        h,
        s.owner,
        null_mut(),
        a.hinst,
        null(),
    );
    skin::corners(hwnd);
    let sel = if select_first { items.iter().position(|i| i.selectable()) } else { None };
    s.levels.push(Level { items, hwnd, rect: rc(px_, py, px_ + w, py + h), rows, sel, key_x: border + left + tw + gap });
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    UpdateWindow(hwnd);
}

unsafe fn close_above(s: &mut Session, keep: usize) {
    while s.levels.len() > keep {
        let l = s.levels.pop().unwrap();
        DestroyWindow(l.hwnd);
    }
}

unsafe fn open_bar(s: &mut Session, i: usize, build: &dyn Fn(usize) -> Vec<MItem>, on_bar: &dyn Fn(Option<usize>), kb: bool) {
    close_above(s, 0);
    s.bar = Some(i);
    on_bar(Some(i));
    let r = s.bar_rects[i];
    open_level(s, build(i), r.left, r.bottom, i32::MIN, r.top, kb);
}

unsafe fn open_sub(s: &mut Session, li: usize, idx: usize, select_first: bool) {
    close_above(s, li + 1);
    let lv = &s.levels[li];
    let MItem::Sub { items, enabled: true, .. } = &lv.items[idx] else { return };
    let items = items.clone();
    let row = lv.rows[idx];
    let k = app().k;
    let x = lv.rect.right - 3 * k;
    let y = lv.rect.top + row.top - 3 * k;
    let alt_x = lv.rect.left + 3 * k;
    open_level(s, items, x, y, alt_x, i32::MIN, select_first);
}

fn hit_row(l: &Level, x: i32, y: i32) -> Option<usize> {
    let (cx, cy) = (x - l.rect.left, y - l.rect.top);
    l.rows.iter().position(|r| pt_in(r, cx, cy)).filter(|&i| l.items[i].selectable())
}

unsafe fn set_sel(l: &mut Level, sel: Option<usize>) {
    if l.sel != sel {
        l.sel = sel;
        InvalidateRect(l.hwnd, null(), 0);
    }
}

unsafe fn activate(s: &mut Session, li: usize, idx: usize, kb: bool) {
    match &s.levels[li].items[idx] {
        MItem::Cmd { id, enabled: true, .. } => {
            s.result = Some(*id);
            s.done = true;
        }
        MItem::Sub { enabled: true, .. } => {
            let open_child = s.levels.len() > li + 1;
            if !open_child {
                open_sub(s, li, idx, kb);
            } else if kb {
                let c = s.levels.len() - 1;
                let first = s.levels[c].items.iter().position(|i| i.selectable());
                set_sel(&mut s.levels[c], first);
            }
        }
        _ => {}
    }
}

/// Run a menu. With `bar` = (index, menubar item rects in screen coords, opened by keyboard),
/// the menu tracks across the menu bar; otherwise it is a context menu at `at`.
pub unsafe fn run(
    owner: HWND,
    bar: Option<(usize, Vec<RECT>, bool)>,
    at: Option<POINT>,
    build: &dyn Fn(usize) -> Vec<MItem>,
    on_bar: &dyn Fn(Option<usize>),
) -> Option<u32> {
    if !SESS.is_null() {
        return None;
    }
    let mut sess = Box::new(Session { levels: Vec::new(), bar: None, bar_rects: Vec::new(), result: None, done: false, owner });
    SESS = &mut *sess;
    let s = &mut *SESS;
    if let Some((i, rects, kb)) = bar {
        s.bar_rects = rects;
        open_bar(s, i, build, on_bar, kb);
    } else if let Some(p) = at {
        open_level(s, build(0), p.x, p.y, p.x, p.y, false);
    }
    SetCapture(owner);
    let mut msg: MSG = std::mem::zeroed();
    while !(*SESS).done {
        let r = GetMessageW(&mut msg, null_mut(), 0, 0);
        if r <= 0 {
            PostQuitMessage(msg.wParam as i32);
            break;
        }
        let s = &mut *SESS;
        let mut cur = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cur);
        match msg.message {
            WM_MOUSEMOVE | WM_NCMOUSEMOVE => on_move(s, cur.x, cur.y, build, on_bar),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN | WM_LBUTTONDBLCLK
            | WM_RBUTTONDBLCLK => on_down(s, cur.x, cur.y, build, on_bar),
            WM_LBUTTONUP | WM_RBUTTONUP => on_up(s, cur.x, cur.y),
            WM_KEYDOWN | WM_SYSKEYDOWN => on_key(s, msg.wParam as u16, build, on_bar),
            WM_CHAR | WM_SYSCHAR | WM_KEYUP | WM_SYSKEYUP | WM_MOUSEWHEEL => {}
            _ => {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let s = &mut *SESS;
        if GetCapture() != owner || GetActiveWindow() != owner {
            s.done = true;
        }
    }
    let s = &mut *SESS;
    close_above(s, 0);
    let result = s.result;
    SESS = null_mut();
    drop(sess);
    if GetCapture() == owner {
        ReleaseCapture();
    }
    on_bar(None);
    result
}

unsafe fn on_move(s: &mut Session, x: i32, y: i32, build: &dyn Fn(usize) -> Vec<MItem>, on_bar: &dyn Fn(Option<usize>)) {
    for li in (0..s.levels.len()).rev() {
        if pt_in(&s.levels[li].rect, x, y) {
            let idx = hit_row(&s.levels[li], x, y);
            if s.levels[li].sel != idx {
                set_sel(&mut s.levels[li], idx);
                close_above(s, li + 1);
                if let Some(i) = idx {
                    if matches!(s.levels[li].items[i], MItem::Sub { enabled: true, .. }) {
                        open_sub(s, li, i, false);
                    }
                }
            }
            return;
        }
    }
    if s.bar.is_some() {
        if let Some(j) = s.bar_rects.iter().position(|r| pt_in(r, x, y)) {
            if Some(j) != s.bar {
                open_bar(s, j, build, on_bar, false);
            }
            return;
        }
    }
    if let Some(l) = s.levels.last_mut() {
        set_sel(l, None);
    }
}

unsafe fn on_down(s: &mut Session, x: i32, y: i32, build: &dyn Fn(usize) -> Vec<MItem>, on_bar: &dyn Fn(Option<usize>)) {
    if s.levels.iter().any(|l| pt_in(&l.rect, x, y)) {
        return;
    }
    if s.bar.is_some() {
        if let Some(j) = s.bar_rects.iter().position(|r| pt_in(r, x, y)) {
            if Some(j) == s.bar {
                s.done = true;
            } else {
                open_bar(s, j, build, on_bar, false);
            }
            return;
        }
    }
    s.done = true;
}

unsafe fn on_up(s: &mut Session, x: i32, y: i32) {
    for li in (0..s.levels.len()).rev() {
        if pt_in(&s.levels[li].rect, x, y) {
            if let Some(i) = hit_row(&s.levels[li], x, y) {
                activate(s, li, i, false);
            }
            return;
        }
    }
}

unsafe fn on_key(s: &mut Session, vk: u16, build: &dyn Fn(usize) -> Vec<MItem>, on_bar: &dyn Fn(Option<usize>)) {
    if s.levels.is_empty() {
        s.done = true;
        return;
    }
    let li = s.levels.len() - 1;
    let n = s.levels[li].items.len();
    let step = |l: &Level, dir: i32| -> Option<usize> {
        if n == 0 {
            return None;
        }
        let mut i = l.sel.map(|v| v as i32).unwrap_or(if dir > 0 { -1 } else { n as i32 });
        for _ in 0..n {
            i = (i + dir).rem_euclid(n as i32);
            if l.items[i as usize].selectable() {
                return Some(i as usize);
            }
        }
        None
    };
    match vk {
        VK_DOWN => {
            let v = step(&s.levels[li], 1);
            set_sel(&mut s.levels[li], v);
        }
        VK_UP => {
            let v = step(&s.levels[li], -1);
            set_sel(&mut s.levels[li], v);
        }
        VK_RIGHT => {
            let sel = s.levels[li].sel;
            if let Some(i) = sel.filter(|&i| matches!(s.levels[li].items[i], MItem::Sub { enabled: true, .. })) {
                open_sub(s, li, i, true);
            } else if let Some(b) = s.bar {
                let nb = (b + 1) % s.bar_rects.len();
                open_bar(s, nb, build, on_bar, true);
            }
        }
        VK_LEFT => {
            if s.levels.len() > 1 {
                close_above(s, li);
            } else if let Some(b) = s.bar {
                let nb = (b + s.bar_rects.len() - 1) % s.bar_rects.len();
                open_bar(s, nb, build, on_bar, true);
            }
        }
        VK_RETURN | VK_SPACE => {
            if let Some(i) = s.levels[li].sel {
                activate(s, li, i, true);
            }
        }
        VK_ESCAPE => {
            if s.levels.len() > 1 {
                close_above(s, li);
            } else {
                s.done = true;
            }
        }
        VK_MENU | VK_F10 | VK_LMENU | VK_RMENU => s.done = true,
        _ => {
            let ch = match vk {
                0x30..=0x39 | 0x41..=0x5A => (vk as u8 as char).to_ascii_lowercase(),
                _ => return,
            };
            let hit = s.levels[li].items.iter().position(|it| it.selectable() && mnemonic(it.text()) == Some(ch));
            if let Some(i) = hit {
                set_sel(&mut s.levels[li], Some(i));
                activate(s, li, i, true);
            }
        }
    }
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !SESS.is_null() {
                if let Some(l) = (*SESS).levels.iter().find(|l| l.hwnd == hwnd) {
                    paint_level(hdc, l);
                }
            }
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn paint_level(hdc: HDC, l: &Level) {
    let a = app();
    let k = a.k;
    let (w, h) = (rw(&l.rect), rh(&l.rect));
    let b = begin_buf(hdc, w, h);
    let dc = b.dc;
    let full = rc(0, 0, w, h);
    if skin::blue() {
        paint_blue(dc, l, &full);
        b.finish();
        return;
    }
    fill(dc, &full, FACE);
    bevel(dc, &full, LIGHT, DKSHADOW, HILITE, SHADOW, k);
    let old = SelectObject(dc, a.font as HGDIOBJ);
    let (_, _, _, left, right) = metrics();
    for (i, it) in l.items.iter().enumerate() {
        let r = l.rows[i];
        if let MItem::Sep = it {
            let y = r.top + (rh(&r) - 2 * k) / 2;
            etched_h(dc, r.left + k, r.right - k, y, k);
            continue;
        }
        let sel = l.sel == Some(i);
        let enabled = match it {
            MItem::Cmd { enabled, .. } | MItem::Sub { enabled, .. } => *enabled,
            _ => false,
        };
        if sel {
            fill(dc, &r, NAVY);
        }
        let fg = if sel { WHITE } else { BLACK };
        let tr_ = rc(r.left + left, r.top, r.right - right, r.bottom);
        let fmt = DT_SINGLELINE | DT_VCENTER | DT_LEFT;
        let draw = |s: &str, rr: &RECT, f: u32| {
            if enabled {
                text(dc, s, rr, f, fg);
            } else if sel {
                text(dc, s, rr, f, SHADOW);
            } else {
                text_embossed(dc, s, rr, f, k);
            }
        };
        draw(it.text(), &tr_, fmt);
        if let MItem::Cmd { key, check, radio, .. } = it {
            if !key.is_empty() {
                draw(key, &rc(l.key_x, r.top, r.right - right, r.bottom), fmt | DT_NOPREFIX);
            }
            if *check {
                let g = if *radio { icons::BULLET } else { icons::CHECK };
                let (gw, gh) = pix_size(g);
                let gx = r.left + (left - gw * k) / 2 + k;
                let gy = r.top + (rh(&r) - gh * k) / 2;
                let c = if !enabled { SHADOW } else { fg };
                pixmap(dc, g, gx, gy, k, c);
            }
        }
        if let MItem::Sub { .. } = it {
            let (gw, gh) = pix_size(icons::SUBARROW);
            let gx = r.right - right / 2 - gw * k / 2;
            let gy = r.top + (rh(&r) - gh * k) / 2;
            pixmap(dc, icons::SUBARROW, gx, gy, k, if enabled { fg } else { SHADOW });
        }
    }
    SelectObject(dc, old);
    b.finish();
}

unsafe fn paint_blue(dc: HDC, l: &Level, full: &RECT) {
    let a = app();
    let k = a.k;
    fill(dc, full, skin::CARD);
    ring(dc, full, skin::EDGE, skin::EDGE, k);
    let old = SelectObject(dc, a.font as HGDIOBJ);
    let (_, _, _, left, right) = metrics();
    for (i, it) in l.items.iter().enumerate() {
        let r = l.rows[i];
        if let MItem::Sep = it {
            let y = (r.top + r.bottom) / 2;
            fillr(dc, r.left + a.px(4), y, r.right - a.px(4), y + k, skin::LINE);
            continue;
        }
        let enabled = matches!(it, MItem::Cmd { enabled: true, .. } | MItem::Sub { enabled: true, .. });
        if l.sel == Some(i) {
            skin::round(dc, &r, a.px(5), Some(if enabled { skin::SELECT } else { skin::OFF_BG }), None);
        }
        let label = matches!(it, MItem::Label(_));
        let fg = if enabled { skin::TEXT } else if label { skin::HEAD } else { skin::OFF_TEXT };
        let fmt = DT_SINGLELINE | DT_VCENTER | DT_LEFT;
        text(dc, it.text(), &rc(r.left + left, r.top, r.right - right, r.bottom), fmt, fg);
        let mark = rc(r.left, r.top, r.left + left, r.bottom);
        match it {
            MItem::Cmd { key, check, radio, .. } => {
                text(dc, key, &rc(l.key_x, r.top, r.right - right, r.bottom), fmt | DT_NOPREFIX, if enabled { skin::DIM } else { fg });
                let on = if enabled { skin::LINK } else { fg };
                if *check && *radio {
                    skin::circle(dc, (mark.left + mark.right) / 2, (r.top + r.bottom) / 2, a.px(7), Some(on), None);
                } else if *check {
                    skin::icon(dc, skin::ico::CHECK, &mark, a.px(16), on);
                }
            }
            MItem::Sub { .. } => skin::icon(dc, skin::ico::ARROW_RIGHT, &rc(r.right - right, r.top, r.right, r.bottom), a.px(16), if enabled { skin::DIM } else { fg }),
            _ => {}
        }
    }
    SelectObject(dc, old);
}
