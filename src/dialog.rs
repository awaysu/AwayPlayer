//! A tiny custom-drawn Windows 95 dialog toolkit (buttons, check boxes, radio buttons,
//! tab pages, sliders, list boxes, drop-down lists and native classic edit boxes).
#![allow(dead_code)]
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::{SetWindowTheme, EM_SETMARGINS, EM_SETSEL, WM_MOUSELEAVE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::app::app;
use crate::gfx::*;
use crate::icons;
use crate::skin;
use crate::util::*;

pub const CLASS: &str = "AwayMPEG.Dialog";
pub const ID_OK: u32 = 1;
pub const ID_CANCEL: u32 = 2;
/// title-bar pin button (fires Ev::Click(ID_PIN) after toggling `pin_on`)
pub const ID_PIN: u32 = 3;

const HOT_CLOSE: usize = usize::MAX;
const HOT_PIN: usize = usize::MAX - 1;

pub enum Kind {
    Button { def: bool },
    Check(bool),
    Radio(bool, u32),
    Label(u32),
    Group,
    Slider { min: i32, max: i32, val: i32 },
    Edit { hwnd: HWND, multi: bool, readonly: bool },
    Tabs { labels: Vec<String>, sel: usize },
    Pixmap { rows: &'static [&'static str], scale: i32 },
    List { items: Vec<String>, sel: Option<usize>, top: usize, cur: Option<usize> },
    /// drop-down list: a field showing the chosen entry, opening a popup list (fires Ev::Change)
    Combo { items: Vec<String>, sel: Option<usize> },
}

pub struct W {
    pub id: u32,
    pub kind: Kind,
    pub r: RECT, // logical (96 dpi) content coords
    pub text: String,
    pub page: Option<usize>,
    pub enabled: bool,
    /// vertical anchoring for resizable dialogs: 0 fixed, 1 stretch, 2 stick to bottom
    pub vanchor: u8,
}

pub enum Ev {
    Click(u32),
    Change(u32),
    Activate(u32),
    /// right click on a list row: (list id, row)
    Context(u32, usize),
}

pub type Handler = Box<dyn FnMut(&mut Dialog, Ev)>;

pub struct Dialog {
    pub hwnd: HWND,
    pub title: String,
    pub cw: i32,
    pub ch: i32,
    pub ws: Vec<W>,
    cur_page: Option<usize>,
    pressed: Option<usize>,
    inside: bool,
    focus: Option<usize>,
    drag: Option<usize>,
    sb_drag: Option<(usize, i32, usize)>,
    pub done: bool,
    pub result: u32,
    handler: Option<Handler>,
    modal: bool,
    close_down: bool,
    close_inside: bool,
    /// show a pushpin button left of the close button
    pub pin_btn: bool,
    pub pin_on: bool,
    pin_down: bool,
    pin_inside: bool,
    active: bool,
    /// widget under the mouse, HOT_CLOSE or HOT_PIN (blue skin highlight)
    hot: Option<usize>,
    /// window can be resized vertically (top/bottom edges)
    pub vresize: bool,
    /// extra pixels of height beyond the design height
    pub extra_h: i32,
    /// a single click on a list row activates it (instead of a double click)
    pub click_activates: bool,
    /// pinned in place (fullscreen playlist): no moving/resizing, never takes activation
    pub pinned: bool,
    /// arrow keys are never used by the widgets and go to the main window (edit mode)
    pub forward_arrows: bool,
    /// edge drag in progress: (edge hit code, start cursor y, start window rect)
    size_drag: Option<(u32, i32, RECT)>,
}

impl Dialog {
    pub fn new(title: &str, cw: i32, ch: i32) -> Box<Dialog> {
        Box::new(Dialog {
            hwnd: null_mut(),
            title: title.into(),
            cw,
            ch,
            ws: Vec::new(),
            cur_page: None,
            pressed: None,
            inside: false,
            focus: None,
            drag: None,
            sb_drag: None,
            done: false,
            result: 0,
            handler: None,
            modal: false,
            close_down: false,
            close_inside: false,
            pin_btn: false,
            pin_on: false,
            pin_down: false,
            pin_inside: false,
            active: true,
            hot: None,
            vresize: false,
            extra_h: 0,
            click_activates: false,
            pinned: false,
            forward_arrows: false,
            size_drag: None,
        })
    }
    pub fn on(&mut self, h: impl FnMut(&mut Dialog, Ev) + 'static) {
        self.handler = Some(Box::new(h));
    }
    pub fn page(&mut self, p: Option<usize>) {
        self.cur_page = p;
    }
    fn add(&mut self, id: u32, kind: Kind, x: i32, y: i32, w: i32, h: i32, text: &str) -> &mut W {
        self.ws.push(W { id, kind, r: rc(x, y, x + w, y + h), text: text.into(), page: self.cur_page, enabled: true, vanchor: 0 });
        self.ws.last_mut().unwrap()
    }
    pub fn button(&mut self, id: u32, t: &str, x: i32, y: i32, w: i32, h: i32, def: bool) -> &mut W {
        self.add(id, Kind::Button { def }, x, y, w, h, t)
    }
    pub fn check(&mut self, id: u32, t: &str, x: i32, y: i32, w: i32, v: bool) -> &mut W {
        self.add(id, Kind::Check(v), x, y, w, 16, t)
    }
    pub fn radio(&mut self, id: u32, group: u32, t: &str, x: i32, y: i32, w: i32, v: bool) -> &mut W {
        self.add(id, Kind::Radio(v, group), x, y, w, 16, t)
    }
    pub fn label(&mut self, id: u32, t: &str, x: i32, y: i32, w: i32, h: i32) -> &mut W {
        self.add(id, Kind::Label(DT_LEFT | DT_WORDBREAK | DT_NOPREFIX), x, y, w, h, t)
    }
    pub fn label_fmt(&mut self, id: u32, t: &str, x: i32, y: i32, w: i32, h: i32, fmt: u32) -> &mut W {
        self.add(id, Kind::Label(fmt), x, y, w, h, t)
    }
    pub fn group(&mut self, t: &str, x: i32, y: i32, w: i32, h: i32) -> &mut W {
        self.add(0, Kind::Group, x, y, w, h, t)
    }
    pub fn slider(&mut self, id: u32, x: i32, y: i32, w: i32, min: i32, max: i32, val: i32) -> &mut W {
        self.add(id, Kind::Slider { min, max, val: val.clamp(min, max) }, x, y, w, 22, "")
    }
    pub fn edit(&mut self, id: u32, t: &str, x: i32, y: i32, w: i32, h: i32, multi: bool, readonly: bool) -> &mut W {
        self.add(id, Kind::Edit { hwnd: null_mut(), multi, readonly }, x, y, w, h, t)
    }
    pub fn tabs(&mut self, id: u32, labels: &[&str], x: i32, y: i32, w: i32, h: i32) -> &mut W {
        let labels = labels.iter().map(|s| s.to_string()).collect();
        self.add(id, Kind::Tabs { labels, sel: 0 }, x, y, w, h, "")
    }
    pub fn pixmap(&mut self, rows: &'static [&'static str], scale: i32, x: i32, y: i32) -> &mut W {
        let (w, h) = pix_size(rows);
        self.add(0, Kind::Pixmap { rows, scale }, x, y, w * scale, h * scale, "")
    }
    pub fn list(&mut self, id: u32, x: i32, y: i32, w: i32, h: i32) -> &mut W {
        self.add(id, Kind::List { items: Vec::new(), sel: None, top: 0, cur: None }, x, y, w, h, "")
    }

    pub fn combo(&mut self, id: u32, x: i32, y: i32, w: i32, h: i32) -> &mut W {
        self.add(id, Kind::Combo { items: Vec::new(), sel: None }, x, y, w, h, "")
    }
    pub fn set_combo(&mut self, id: u32, new_items: Vec<String>, new_sel: Option<usize>) {
        if let Some(i) = self.find(id) {
            if let Kind::Combo { items, sel } = &mut self.ws[i].kind {
                *sel = new_sel.filter(|&s| s < new_items.len());
                *items = new_items;
            }
            self.inv();
        }
    }
    pub fn combo_sel(&self, id: u32) -> Option<usize> {
        match self.find(id).map(|i| &self.ws[i].kind) {
            Some(Kind::Combo { sel, .. }) => *sel,
            _ => None,
        }
    }
    /// Run a popup menu at a screen position on behalf of this window.
    pub unsafe fn popup(&self, items: Vec<crate::menu::MItem>, pt: POINT) -> Option<u32> {
        // the popup closes as soon as its owner is not the active window: a pinned window
        // (playlist beside a maximized / fullscreen player) never activates, so the popup
        // must belong to the window that is active, normally the player
        let active = GetActiveWindow();
        let owner = if active.is_null() { self.hwnd } else { active };
        crate::menu::run(owner, None, Some(pt), &|_| items.clone(), &|_| {})
    }
    /// Open the popup list of a drop-down below it; a pick fires Ev::Change.
    unsafe fn drop_down(&mut self, i: usize) {
        let r = self.px_rect(i);
        let Kind::Combo { items, sel } = &self.ws[i].kind else { return };
        if items.is_empty() {
            return;
        }
        let mi: Vec<crate::menu::MItem> =
            items.iter().enumerate().map(|(n, t)| crate::menu::MItem::cmd(&t.replace('&', "&&"), "", n as u32 + 1).radio(*sel == Some(n))).collect();
        let mut pt = POINT { x: r.left, y: r.bottom };
        ClientToScreen(self.hwnd, &mut pt);
        let pick = self.popup(mi, pt);
        if let Some(c) = pick {
            let id = self.ws[i].id;
            if let Kind::Combo { sel, .. } = &mut self.ws[i].kind {
                *sel = Some(c as usize - 1);
            }
            self.inv();
            self.fire(Ev::Change(id));
        }
    }

    fn find(&self, id: u32) -> Option<usize> {
        self.ws.iter().position(|w| w.id == id && id != 0)
    }
    pub fn checked(&self, id: u32) -> bool {
        match self.find(id).map(|i| &self.ws[i].kind) {
            Some(Kind::Check(v)) | Some(Kind::Radio(v, _)) => *v,
            _ => false,
        }
    }
    pub fn set_checked(&mut self, id: u32, b: bool) {
        if let Some(i) = self.find(id) {
            match &mut self.ws[i].kind {
                Kind::Check(v) | Kind::Radio(v, _) => *v = b,
                _ => {}
            }
            self.inv();
        }
    }
    pub fn slider_val(&self, id: u32) -> i32 {
        match self.find(id).map(|i| &self.ws[i].kind) {
            Some(Kind::Slider { val, .. }) => *val,
            _ => 0,
        }
    }
    pub fn set_slider(&mut self, id: u32, v: i32) {
        if let Some(i) = self.find(id) {
            if let Kind::Slider { val, min, max } = &mut self.ws[i].kind {
                *val = v.clamp(*min, *max);
            }
            self.inv();
        }
    }
    pub fn set_text(&mut self, id: u32, t: &str) {
        if let Some(i) = self.find(id) {
            self.ws[i].text = t.into();
            if let Kind::Edit { hwnd, .. } = self.ws[i].kind {
                if !hwnd.is_null() {
                    unsafe { SetWindowTextW(hwnd, wz(t).as_ptr()) };
                }
            }
            self.inv();
        }
    }
    pub fn text_of(&self, id: u32) -> String {
        let Some(i) = self.find(id) else { return String::new() };
        if let Kind::Edit { hwnd, .. } = self.ws[i].kind {
            if !hwnd.is_null() {
                unsafe {
                    let n = GetWindowTextLengthW(hwnd);
                    let mut buf = vec![0u16; n as usize + 1];
                    GetWindowTextW(hwnd, buf.as_mut_ptr(), n + 1);
                    return from_wide(&buf);
                }
            }
        }
        self.ws[i].text.clone()
    }
    pub fn set_enabled(&mut self, id: u32, b: bool) {
        if let Some(i) = self.find(id) {
            self.ws[i].enabled = b;
            self.inv();
        }
    }
    pub fn tab(&self) -> usize {
        self.ws.iter().find_map(|w| if let Kind::Tabs { sel, .. } = w.kind { Some(sel) } else { None }).unwrap_or(0)
    }
    pub fn set_list(&mut self, id: u32, new_items: Vec<String>, new_cur: Option<usize>) {
        if let Some(i) = self.find(id) {
            if let Kind::List { items, sel, cur, top } = &mut self.ws[i].kind {
                *items = new_items;
                *cur = new_cur;
                if sel.map(|s| s >= items.len()).unwrap_or(false) {
                    *sel = if items.is_empty() { None } else { Some(items.len() - 1) };
                }
                if *top >= items.len() {
                    *top = 0;
                }
            }
            self.inv();
        }
    }
    pub fn list_sel(&self, id: u32) -> Option<usize> {
        match self.find(id).map(|i| &self.ws[i].kind) {
            Some(Kind::List { sel, .. }) => *sel,
            _ => None,
        }
    }
    pub fn set_list_sel(&mut self, id: u32, s: Option<usize>) {
        if let Some(i) = self.find(id) {
            if let Kind::List { sel, .. } = &mut self.ws[i].kind {
                *sel = s;
            }
            self.ensure_visible(i);
            self.inv();
        }
    }
    /// Scroll a list so that a row (e.g. the playing entry) is visible.
    pub fn list_show(&mut self, id: u32, row: usize) {
        if let Some(i) = self.find(id) {
            let (_, _, vis, _) = self.list_metrics(i);
            if let Kind::List { top, items, .. } = &mut self.ws[i].kind {
                if row < items.len() {
                    if row < *top {
                        *top = row;
                    } else if row >= *top + vis {
                        *top = row + 1 - vis;
                    }
                }
            }
            self.inv();
        }
    }
    pub fn close(&mut self, result: u32) {
        self.result = result;
        self.done = true;
        if !self.modal && !self.hwnd.is_null() {
            unsafe { DestroyWindow(self.hwnd) };
        }
    }
    pub fn inv(&self) {
        if !self.hwnd.is_null() {
            unsafe { InvalidateRect(self.hwnd, null(), 0) };
        }
    }

    // ------------------------------------------------------------ geometry
    fn frame(&self) -> i32 {
        if skin::blue() {
            return app().k;
        }
        app().px(3).max(3 * app().k)
    }
    fn title_h(&self) -> i32 {
        app().px(skin::pick(18, 32))
    }
    fn origin(&self) -> (i32, i32) {
        let f = self.frame();
        (f, f + self.title_h() + app().px(1))
    }
    pub fn to_px(&self, r: &RECT) -> RECT {
        let a = app();
        let (ox, oy) = self.origin();
        rc(ox + a.px(r.left), oy + a.px(r.top), ox + a.px(r.right), oy + a.px(r.bottom))
    }
    /// Widget rect in client pixels, honouring vertical anchoring.
    pub fn px_rect(&self, i: usize) -> RECT {
        let mut r = self.to_px(&self.ws[i].r);
        match self.ws[i].vanchor {
            1 => r.bottom += self.extra_h,
            2 => {
                r.top += self.extra_h;
                r.bottom += self.extra_h;
            }
            _ => {}
        }
        r
    }
    fn base_outer(&self) -> (i32, i32) {
        let a = app();
        let (ox, oy) = self.origin();
        (ox + a.px(self.cw) + self.frame(), oy + a.px(self.ch) + self.frame())
    }
    pub fn outer_size(&self) -> (i32, i32) {
        let (w, h) = self.base_outer();
        (w, h + self.extra_h)
    }
    fn title_rect(&self) -> RECT {
        let f = self.frame();
        let (w, _) = self.outer_size();
        rc(f, f, w - f, f + self.title_h())
    }
    fn close_rect(&self) -> RECT {
        let a = app();
        let t = self.title_rect();
        let bw = a.px(skin::pick(16, 28));
        let bh = a.px(skin::pick(14, 22));
        let top = t.top + (rh(&t) - bh) / 2;
        rc(t.right - a.px(2) - bw, top, t.right - a.px(2), top + bh)
    }
    fn pin_rect(&self) -> RECT {
        if !self.pin_btn {
            return empty();
        }
        let c = self.close_rect();
        let gap = app().px(2);
        rc(c.left - gap - rw(&c), c.top, c.left - gap, c.bottom)
    }
    fn visible(&self, i: usize) -> bool {
        match self.ws[i].page {
            None => true,
            Some(p) => p == self.tab(),
        }
    }
    fn focusable(&self, i: usize) -> bool {
        self.visible(i)
            && self.ws[i].enabled
            && matches!(
                self.ws[i].kind,
                Kind::Button { .. } | Kind::Check(_) | Kind::Radio(..) | Kind::Slider { .. } | Kind::Edit { .. } | Kind::Tabs { .. } | Kind::List { .. } | Kind::Combo { .. }
            )
    }
    unsafe fn tab_rects(&self, i: usize, dc: HDC) -> Vec<RECT> {
        let a = app();
        let r = self.px_rect(i);
        let Kind::Tabs { labels, .. } = &self.ws[i].kind else { return vec![] };
        let th = tab_h();
        let mut x = r.left + a.px(2);
        let mut v = Vec::new();
        for l in labels {
            let w = text_size(dc, l, 0).0 + a.px(skin::pick(12, 18));
            v.push(rc(x, r.top + a.px(2), x + w, r.top + th));
            x += w;
        }
        v
    }
    fn list_metrics(&self, i: usize) -> (RECT, i32, usize, bool) {
        let a = app();
        let r = self.px_rect(i);
        let inner = deflate(&r, 2 * a.k);
        let row_h = a.text_h_list + a.px(4);
        let vis = (rh(&inner) / row_h).max(1) as usize;
        let n = if let Kind::List { items, .. } = &self.ws[i].kind { items.len() } else { 0 };
        (inner, row_h, vis, n > vis)
    }
    fn ensure_visible(&mut self, i: usize) {
        let (_, _, vis, _) = self.list_metrics(i);
        if let Kind::List { sel: Some(s), top, .. } = &mut self.ws[i].kind {
            if *s < *top {
                *top = *s;
            } else if *s >= *top + vis {
                *top = *s + 1 - vis;
            }
        }
    }
    fn scroll_list(&mut self, i: usize, delta: i32) {
        let (_, _, vis, _) = self.list_metrics(i);
        if let Kind::List { items, top, .. } = &mut self.ws[i].kind {
            let maxtop = items.len().saturating_sub(vis) as i32;
            *top = (*top as i32 + delta).clamp(0, maxtop.max(0)) as usize;
        }
        self.inv();
    }

    fn fire(&mut self, e: Ev) {
        if let Some(mut h) = self.handler.take() {
            h(self, e);
            if self.handler.is_none() {
                self.handler = Some(h);
            }
        } else if let Ev::Click(id) = e {
            if id == ID_OK || id == ID_CANCEL {
                self.close(id);
            }
        }
    }

    /// Fit an open dialog to a skin that was just switched.
    pub unsafe fn reskin(&mut self) {
        if self.hwnd.is_null() {
            return;
        }
        let a = app();
        skin::corners(self.hwnd);
        let (w, h) = self.outer_size();
        SetWindowPos(self.hwnd, null_mut(), 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER);
        for i in 0..self.ws.len() {
            if let Kind::Edit { hwnd, multi, .. } = self.ws[i].kind {
                let r = edit_inner(&self.px_rect(i), multi);
                SendMessageW(hwnd, WM_SETFONT, a.font as WPARAM, 1);
                SetWindowPos(hwnd, null_mut(), r.left, r.top, rw(&r), rh(&r), SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        // rebuilding the playlist window may have taken the activation
        SetActiveWindow(self.hwnd);
        self.inv();
    }

    fn sync_edits(&self) {
        for i in 0..self.ws.len() {
            if let Kind::Edit { hwnd, .. } = self.ws[i].kind {
                if !hwnd.is_null() {
                    unsafe { ShowWindow(hwnd, if self.visible(i) { SW_SHOW } else { SW_HIDE }) };
                }
            }
        }
    }

    fn set_focus(&mut self, i: Option<usize>) {
        self.focus = i;
        if self.pinned {
            // a pinned (fullscreen) window must never take activation away from the player
            self.inv();
            return;
        }
        unsafe {
            match i.map(|i| &self.ws[i].kind) {
                Some(Kind::Edit { hwnd, .. }) => {
                    SetFocus(*hwnd);
                    SendMessageW(*hwnd, EM_SETSEL, 0, -1);
                }
                _ => {
                    SetFocus(self.hwnd);
                }
            }
        }
        self.inv();
    }
    fn move_focus(&mut self, dir: i32) {
        let n = self.ws.len() as i32;
        let mut i = self.focus.map(|f| f as i32).unwrap_or(-1);
        for _ in 0..n {
            i = (i + dir).rem_euclid(n);
            if self.focusable(i as usize) {
                self.set_focus(Some(i as usize));
                return;
            }
        }
    }
    fn default_button(&self) -> Option<usize> {
        self.ws.iter().position(|w| matches!(w.kind, Kind::Button { def: true }))
    }

    fn click(&mut self, i: usize) {
        let id = self.ws[i].id;
        match &mut self.ws[i].kind {
            Kind::Button { .. } => self.fire(Ev::Click(id)),
            Kind::Check(v) => {
                *v = !*v;
                self.inv();
                self.fire(Ev::Change(id));
            }
            Kind::Radio(_, g) => {
                let g = *g;
                for w in self.ws.iter_mut() {
                    if let Kind::Radio(v, g2) = &mut w.kind {
                        if *g2 == g {
                            *v = w.id == id;
                        }
                    }
                }
                self.inv();
                self.fire(Ev::Change(id));
            }
            _ => {}
        }
    }

    fn slider_geom(&self, i: usize) -> (RECT, i32, i32) {
        let a = app();
        let r = self.px_rect(i);
        let tw = a.px(11);
        (r, r.left + tw / 2, r.right - tw / 2)
    }
    fn slider_set_from_x(&mut self, i: usize, x: i32) {
        let (_, x0, x1) = self.slider_geom(i);
        let id = self.ws[i].id;
        if let Kind::Slider { min, max, val } = &mut self.ws[i].kind {
            let t = ((x - x0) as f64 / (x1 - x0).max(1) as f64).clamp(0.0, 1.0);
            let nv = *min + ((*max - *min) as f64 * t).round() as i32;
            if nv != *val {
                *val = nv;
                self.inv();
                self.fire(Ev::Change(id));
            }
        }
    }

    unsafe fn key(&mut self, vk: u16) -> bool {
        let shift = GetKeyState(VK_SHIFT as i32) < 0;
        match vk {
            VK_ESCAPE => {
                self.fire(Ev::Click(ID_CANCEL));
                true
            }
            VK_TAB => {
                self.move_focus(if shift { -1 } else { 1 });
                true
            }
            VK_RETURN => {
                if let Some(f) = self.focus {
                    match self.ws[f].kind {
                        Kind::Edit { multi: true, readonly: false, .. } => return false,
                        Kind::Button { .. } => {
                            self.click(f);
                            return true;
                        }
                        Kind::List { sel: Some(_), .. } => {
                            let id = self.ws[f].id;
                            self.fire(Ev::Activate(id));
                            return true;
                        }
                        _ => {}
                    }
                }
                if let Some(d) = self.default_button() {
                    if self.ws[d].enabled {
                        self.click(d);
                    }
                }
                true
            }
            VK_SPACE => {
                if let Some(f) = self.focus {
                    if matches!(self.ws[f].kind, Kind::Button { .. } | Kind::Check(_) | Kind::Radio(..)) {
                        self.click(f);
                        return true;
                    }
                }
                false
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN if self.forward_arrows => false,
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT => {
                let Some(f) = self.focus else { return false };
                let d: i32 = if vk == VK_LEFT || vk == VK_UP { -1 } else { 1 };
                let id = self.ws[f].id;
                match &mut self.ws[f].kind {
                    Kind::Slider { min, max, val } => {
                        let step = if vk == VK_PRIOR || vk == VK_NEXT { ((*max - *min) / 10).max(1) } else { 1 };
                        let nv = (*val + d * step).clamp(*min, *max);
                        if nv != *val {
                            *val = nv;
                            self.inv();
                            self.fire(Ev::Change(id));
                        }
                        true
                    }
                    Kind::Combo { items, sel } => {
                        if vk == VK_DOWN && GetKeyState(VK_MENU as i32) < 0 {
                            self.drop_down(f);
                            return true;
                        }
                        if items.is_empty() {
                            return true;
                        }
                        let next = (sel.map(|s| s as i32).unwrap_or(-1) + d).clamp(0, items.len() as i32 - 1) as usize;
                        if Some(next) != *sel {
                            *sel = Some(next);
                            self.inv();
                            self.fire(Ev::Change(id));
                        }
                        true
                    }
                    Kind::Tabs { labels, sel } => {
                        let n = labels.len() as i32;
                        *sel = (*sel as i32 + d).rem_euclid(n) as usize;
                        self.sync_edits();
                        self.inv();
                        self.fire(Ev::Change(id));
                        true
                    }
                    // Left / Right stay player shortcuts (seek) even when a list has focus
                    Kind::List { .. } if vk == VK_LEFT || vk == VK_RIGHT => false,
                    Kind::List { items, sel, cur, .. } => {
                        if items.is_empty() {
                            return true;
                        }
                        let step = if vk == VK_PRIOR || vk == VK_NEXT { 10 } else { 1 };
                        let base = sel.or(*cur).map(|s| s as i32).unwrap_or(-1);
                        let next = (base + d * step).clamp(0, items.len() as i32 - 1) as usize;
                        if self.click_activates && Some(next) == *cur && sel.is_none() {
                            return true; // already playing the first/last entry
                        }
                        *sel = Some(next);
                        self.ensure_visible(f);
                        self.inv();
                        // playlist: moving with the arrow keys plays the entry right away
                        self.fire(if self.click_activates { Ev::Activate(id) } else { Ev::Change(id) });
                        true
                    }
                    _ => false,
                }
            }
            // modal dialogs: a letter / digit presses the button with that mnemonic (&Y, &N ...)
            _ if self.modal && ((0x30..=0x39).contains(&vk) || (0x41..=0x5A).contains(&vk)) => {
                let key = (vk as u8 as char).to_ascii_lowercase();
                let hit = (0..self.ws.len()).find(|&i| {
                    matches!(self.ws[i].kind, Kind::Button { .. }) && self.ws[i].enabled && self.visible(i) && mnemonic_of(&self.ws[i].text) == Some(key)
                });
                match hit {
                    Some(i) => {
                        self.click(i);
                        true
                    }
                    None => false,
                }
            }
            _ => false,
        }
    }
}

/// Height of the tab labels above a tab page.
fn tab_h() -> i32 {
    app().px(skin::pick(18, 24))
}
/// Where the native edit control sits inside its frame.
fn edit_inner(r: &RECT, multi: bool) -> RECT {
    let a = app();
    let mut i = deflate(r, 2 * a.k);
    if skin::blue() {
        i.left += a.px(4);
        i.right -= a.px(4);
        if !multi {
            // one line: centred vertically
            i.top += ((rh(&i) - a.text_h) / 2).max(0);
        }
    }
    i
}
/// Line height for message boxes (logical px).
fn line_h() -> i32 {
    skin::pick(14, 17)
}

/// The character after a single '&' in a label, lower-cased.
fn mnemonic_of(t: &str) -> Option<char> {
    let mut it = t.chars();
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

pub unsafe fn register(hinst: HINSTANCE) {
    let cls = wz(CLASS);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS,
        lpfnWndProc: Some(dlg_proc),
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

unsafe fn create(owner: HWND, d: *mut Dialog) {
    let a = app();
    let dd = &mut *d;
    let (w, h) = dd.outer_size();
    let mut orc = std::mem::zeroed::<RECT>();
    GetWindowRect(owner, &mut orc);
    let mut x = orc.left + (rw(&orc) - w) / 2;
    let mut y = orc.top + (rh(&orc) - h) / 2;
    let hm = MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(hm, &mut mi);
    x = x.clamp(mi.rcWork.left, (mi.rcWork.right - w).max(mi.rcWork.left));
    y = y.clamp(mi.rcWork.top, (mi.rcWork.bottom - h).max(mi.rcWork.top));
    let cls = wz(CLASS);
    let title = wz(&dd.title);
    let hwnd = CreateWindowExW(0, cls.as_ptr(), title.as_ptr(), WS_POPUP | WS_SYSMENU | WS_CLIPCHILDREN, x, y, w, h, owner, null_mut(), a.hinst, d as *const _);
    dd.hwnd = hwnd;
    // the dialog surface itself takes no IME input (edit boxes keep theirs)
    windows_sys::Win32::UI::Input::Ime::ImmAssociateContextEx(hwnd, null_mut(), 0);
    skin::corners(hwnd);
    let edit_cls = wz("EDIT");
    let empty_w = wz("");
    for i in 0..dd.ws.len() {
        let r = dd.px_rect(i);
        let text = wz(&dd.ws[i].text);
        if let Kind::Edit { hwnd: eh, multi, readonly } = &mut dd.ws[i].kind {
            let mut style = WS_CHILD | WS_TABSTOP;
            if *multi {
                style |= (ES_MULTILINE | ES_AUTOVSCROLL) as u32 | WS_VSCROLL;
            } else {
                style |= ES_AUTOHSCROLL as u32;
            }
            if *readonly {
                style |= ES_READONLY as u32;
            }
            let ir = edit_inner(&r, *multi);
            *eh = CreateWindowExW(0, edit_cls.as_ptr(), text.as_ptr(), style, ir.left, ir.top, rw(&ir), rh(&ir), hwnd, i as HMENU, a.hinst, null());
            if !skin::blue() {
                SetWindowTheme(*eh, empty_w.as_ptr(), empty_w.as_ptr());
            }
            SendMessageW(*eh, WM_SETFONT, a.font as WPARAM, 0);
            if !*multi {
                SendMessageW(*eh, EM_SETMARGINS, (EC_LEFTMARGIN | EC_RIGHTMARGIN) as WPARAM, (a.px(2) | (a.px(2) << 16)) as LPARAM);
            }
        }
    }
    dd.sync_edits();
    ShowWindow(hwnd, if dd.pinned { SW_SHOWNOACTIVATE } else { SW_SHOW });
    // initial focus: first edit, else default button
    let first_edit = (0..dd.ws.len()).find(|&i| matches!(dd.ws[i].kind, Kind::Edit { readonly: false, .. }) && dd.visible(i));
    let f = first_edit.or_else(|| dd.default_button()).or_else(|| (0..dd.ws.len()).find(|&i| dd.focusable(i)));
    dd.set_focus(f);
}

/// Show a dialog modally; returns it after it closes so values can be read.
pub unsafe fn run_modal(owner: HWND, d: Box<Dialog>) -> Box<Dialog> {
    let p = Box::into_raw(d);
    (*p).modal = true;
    create(owner, p);
    EnableWindow(owner, 0);
    let mut msg: MSG = std::mem::zeroed();
    while !(*p).done {
        let r = GetMessageW(&mut msg, null_mut(), 0, 0);
        if r <= 0 {
            PostQuitMessage(msg.wParam as i32);
            break;
        }
        if msg.message == WM_KEYDOWN && (msg.hwnd == (*p).hwnd || GetParent(msg.hwnd) == (*p).hwnd) {
            if msg.hwnd != (*p).hwnd {
                // key in an edit box: let the dialog handle navigation keys
                let vk = msg.wParam as u16;
                if matches!(vk, VK_ESCAPE | VK_TAB | VK_RETURN) && (*p).key(vk) {
                    continue;
                }
            } else if (*p).key(msg.wParam as u16) {
                continue;
            }
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    EnableWindow(owner, 1);
    // keep what was typed: edit boxes die with the window, text_of() reads the copy afterwards
    let dd = &mut *p;
    for i in 0..dd.ws.len() {
        if let Kind::Edit { hwnd: eh, .. } = dd.ws[i].kind {
            if !eh.is_null() {
                dd.ws[i].text = dd.text_of(dd.ws[i].id);
            }
        }
        if let Kind::Edit { hwnd: eh, .. } = &mut dd.ws[i].kind {
            *eh = null_mut();
        }
    }
    let hwnd = (*p).hwnd;
    if !hwnd.is_null() {
        SetActiveWindow(owner);
        DestroyWindow(hwnd);
    }
    Box::from_raw(p)
}

/// Show a modeless dialog; it frees itself when its window is destroyed.
pub unsafe fn show_modeless(owner: HWND, d: Box<Dialog>) -> HWND {
    let p = Box::into_raw(d);
    (*p).modal = false;
    create(owner, p);
    (*p).hwnd
}

pub unsafe fn from_hwnd<'a>(hwnd: HWND) -> Option<&'a mut Dialog> {
    if hwnd.is_null() || IsWindow(hwnd) == 0 {
        return None;
    }
    let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Dialog;
    if p.is_null() { None } else { Some(&mut *p) }
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lp as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Dialog;
    if p.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let d = &mut *p;
    match msg {
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            if !d.modal {
                d.hwnd = null_mut();
                drop(Box::from_raw(p));
            } else {
                d.hwnd = null_mut();
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint(d, hdc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEACTIVATE => {
            if d.pinned {
                return MA_NOACTIVATE as LRESULT;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_SETCURSOR => {
            let ht = (lp as u32) & 0xFFFF;
            if d.vresize && !d.pinned && (ht == HTTOP || ht == HTBOTTOM) {
                SetCursor(LoadCursorW(null_mut(), IDC_SIZENS));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_NCLBUTTONDOWN => {
            // our own edge dragging: borderless popups cannot use the system sizing loop
            let ht = wp as u32;
            if d.vresize && !d.pinned && (ht == HTTOP || ht == HTBOTTOM) {
                let mut wr = std::mem::zeroed::<RECT>();
                GetWindowRect(hwnd, &mut wr);
                d.size_drag = Some((ht, y_of(lp), wr));
                SetCapture(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_ACTIVATE => {
            d.active = (wp & 0xFFFF) != 0;
            d.inv();
            0
        }
        WM_NCHITTEST => {
            let mut pt = POINT { x: x_of(lp), y: y_of(lp) };
            ScreenToClient(hwnd, &mut pt);
            if d.pinned {
                return HTCLIENT as LRESULT;
            }
            if d.vresize {
                let mut cr = std::mem::zeroed::<RECT>();
                GetClientRect(hwnd, &mut cr);
                let zone = d.frame() + app().px(4);
                if pt.y < zone {
                    return HTTOP as LRESULT;
                }
                if pt.y >= cr.bottom - zone {
                    return HTBOTTOM as LRESULT;
                }
            }
            if pt_in(&d.title_rect(), pt.x, pt.y) && !pt_in(&d.close_rect(), pt.x, pt.y) && !pt_in(&d.pin_rect(), pt.x, pt.y) {
                HTCAPTION as LRESULT
            } else {
                HTCLIENT as LRESULT
            }
        }
        WM_GETMINMAXINFO => {
            if d.vresize {
                let mm = &mut *(lp as *mut MINMAXINFO);
                let (w, h) = d.base_outer();
                mm.ptMinTrackSize.x = w;
                mm.ptMaxTrackSize.x = w;
                mm.ptMinTrackSize.y = (h - app().px(d.ch) / 2).max(app().px(150));
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_SIZE => {
            if d.vresize {
                let (_, h) = d.base_outer();
                let mut cr = std::mem::zeroed::<RECT>();
                GetClientRect(hwnd, &mut cr);
                d.extra_h = cr.bottom - h;
                d.inv();
            }
            0
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let dc = wp as HDC;
            SetBkColor(dc, WHITE);
            SetTextColor(dc, skin::pick(BLACK, skin::TEXT));
            GetStockObject(WHITE_BRUSH) as LRESULT
        }
        WM_MOUSELEAVE => {
            if d.hot.take().is_some() {
                d.inv();
            }
            0
        }
        WM_CLOSE => {
            d.fire(Ev::Click(ID_CANCEL));
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_SYSCHAR => {
            // modeless windows (playlist) pass unhandled keys on to the main window,
            // so the player shortcuts keep working while they have focus
            if !d.modal {
                if msg == WM_KEYDOWN && d.key(wp as u16) {
                    return 0;
                }
                let owner = GetWindow(hwnd, GW_OWNER);
                if !owner.is_null() && !(msg == WM_SYSKEYDOWN && wp as u16 == VK_F4) {
                    return SendMessageW(owner, msg, wp, lp);
                }
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xFFFF) as u16 as i16 as i32;
            if let Some(i) = d.ws.iter().position(|w| matches!(w.kind, Kind::List { .. })) {
                d.scroll_list(i, -delta / 40);
            }
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            mouse_down(d, x_of(lp), y_of(lp), msg == WM_LBUTTONDBLCLK);
            0
        }
        WM_MOUSEMOVE => {
            mouse_move(d, x_of(lp), y_of(lp));
            0
        }
        WM_LBUTTONUP => {
            mouse_up(d, x_of(lp), y_of(lp));
            0
        }
        WM_RBUTTONUP => {
            right_click(d, x_of(lp), y_of(lp));
            0
        }
        WM_CAPTURECHANGED => {
            d.size_drag = None;
            d.pressed = None;
            d.drag = None;
            d.sb_drag = None;
            d.close_down = false;
            d.pin_down = false;
            d.inv();
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn mouse_down(d: &mut Dialog, x: i32, y: i32, dbl: bool) {
    if d.pin_btn && pt_in(&d.pin_rect(), x, y) {
        d.pin_down = true;
        d.pin_inside = true;
        SetCapture(d.hwnd);
        d.inv();
        return;
    }
    if pt_in(&d.close_rect(), x, y) {
        d.close_down = true;
        d.close_inside = true;
        SetCapture(d.hwnd);
        d.inv();
        return;
    }
    for i in 0..d.ws.len() {
        if !d.visible(i) || !d.ws[i].enabled {
            continue;
        }
        let r = d.px_rect(i);
        match &d.ws[i].kind {
            Kind::Tabs { .. } => {
                let dc = GetDC(d.hwnd);
                let old = SelectObject(dc, app().font as HGDIOBJ);
                let trs = d.tab_rects(i, dc);
                SelectObject(dc, old);
                ReleaseDC(d.hwnd, dc);
                if let Some(t) = trs.iter().position(|tr| pt_in(&rc(tr.left, tr.top - app().px(2), tr.right, tr.bottom), x, y)) {
                    let id = d.ws[i].id;
                    if let Kind::Tabs { sel, .. } = &mut d.ws[i].kind {
                        *sel = t;
                    }
                    d.sync_edits();
                    d.set_focus(Some(i));
                    d.fire(Ev::Change(id));
                    return;
                }
                continue;
            }
            _ => {}
        }
        if !pt_in(&r, x, y) {
            continue;
        }
        match &d.ws[i].kind {
            Kind::Button { .. } | Kind::Check(_) | Kind::Radio(..) => {
                d.pressed = Some(i);
                d.inside = true;
                d.set_focus(Some(i));
                SetCapture(d.hwnd);
                d.inv();
                return;
            }
            Kind::Slider { .. } => {
                d.drag = Some(i);
                d.set_focus(Some(i));
                SetCapture(d.hwnd);
                d.slider_set_from_x(i, x);
                return;
            }
            Kind::List { .. } => {
                d.set_focus(Some(i));
                let (inner, row_h, vis, sb) = d.list_metrics(i);
                let sbw = app().px(16);
                if sb && x >= inner.right - sbw {
                    let up = rc(inner.right - sbw, inner.top, inner.right, inner.top + sbw);
                    let down = rc(inner.right - sbw, inner.bottom - sbw, inner.right, inner.bottom);
                    if pt_in(&up, x, y) {
                        d.scroll_list(i, -1);
                    } else if pt_in(&down, x, y) {
                        d.scroll_list(i, 1);
                    } else {
                        let (thumb, _) = list_thumb(d, i);
                        if pt_in(&thumb, x, y) {
                            let top = if let Kind::List { top, .. } = d.ws[i].kind { top } else { 0 };
                            d.sb_drag = Some((i, y, top));
                            SetCapture(d.hwnd);
                        } else if y < thumb.top {
                            d.scroll_list(i, -(vis as i32));
                        } else {
                            d.scroll_list(i, vis as i32);
                        }
                    }
                    return;
                }
                let id = d.ws[i].id;
                if let Kind::List { items, sel, top, .. } = &mut d.ws[i].kind {
                    let row = (*top as i32 + (y - inner.top) / row_h) as usize;
                    if row < items.len() {
                        *sel = Some(row);
                        d.inv();
                        if d.click_activates {
                            if !dbl {
                                d.fire(Ev::Activate(id));
                            }
                        } else {
                            d.fire(Ev::Change(id));
                            if dbl {
                                d.fire(Ev::Activate(id));
                            }
                        }
                    }
                }
                return;
            }
            Kind::Edit { hwnd, .. } => {
                SetFocus(*hwnd);
                return;
            }
            Kind::Combo { .. } => {
                d.set_focus(Some(i));
                d.drop_down(i);
                return;
            }
            _ => {}
        }
    }
}

unsafe fn right_click(d: &mut Dialog, x: i32, y: i32) {
    let hit = (0..d.ws.len()).find(|&i| d.visible(i) && d.ws[i].enabled && matches!(d.ws[i].kind, Kind::List { .. }) && pt_in(&d.px_rect(i), x, y));
    let Some(i) = hit else { return };
    let (inner, row_h, vis, sb) = d.list_metrics(i);
    if !pt_in(&inner, x, y) || (sb && x >= inner.right - app().px(16)) {
        return;
    }
    let Kind::List { items, top, .. } = &d.ws[i].kind else { return };
    let line = ((y - inner.top) / row_h) as usize;
    let row = *top + line;
    if line < vis && row < items.len() {
        let id = d.ws[i].id;
        d.fire(Ev::Context(id, row));
    }
}

unsafe fn mouse_move(d: &mut Dialog, x: i32, y: i32) {
    if let Some((edge, y0, wr)) = d.size_drag {
        let mut cur = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cur);
        let dy = cur.y - y0;
        let (_, base_h) = d.base_outer();
        let min_h = (base_h - app().px(d.ch) / 2).max(app().px(150));
        let (mut top, mut bottom) = (wr.top, wr.bottom);
        if edge == HTTOP {
            top = (wr.top + dy).min(wr.bottom - min_h);
        } else {
            bottom = (wr.bottom + dy).max(wr.top + min_h);
        }
        SetWindowPos(d.hwnd, null_mut(), wr.left, top, rw(&wr), bottom - top, SWP_NOZORDER | SWP_NOACTIVATE);
        return;
    }
    if d.pin_down {
        let inside = pt_in(&d.pin_rect(), x, y);
        if inside != d.pin_inside {
            d.pin_inside = inside;
            d.inv();
        }
    } else if d.close_down {
        let inside = pt_in(&d.close_rect(), x, y);
        if inside != d.close_inside {
            d.close_inside = inside;
            d.inv();
        }
    } else if let Some(i) = d.pressed {
        let inside = pt_in(&d.px_rect(i), x, y);
        if inside != d.inside {
            d.inside = inside;
            d.inv();
        }
    } else if let Some(i) = d.drag {
        d.slider_set_from_x(i, x);
    } else if let Some((i, y0, top0)) = d.sb_drag {
        let (inner, _, vis, _) = d.list_metrics(i);
        let n = if let Kind::List { items, .. } = &d.ws[i].kind { items.len() } else { 0 };
        let (thumb, track_h) = list_thumb(d, i);
        let free = (track_h - rh(&thumb)).max(1);
        let maxtop = n.saturating_sub(vis);
        let nt = (top0 as i32 + ((y - y0) as f64 * maxtop as f64 / free as f64).round() as i32).clamp(0, maxtop as i32);
        let _ = inner;
        if let Kind::List { top, .. } = &mut d.ws[i].kind {
            *top = nt as usize;
        }
        d.inv();
    } else if skin::blue() {
        let hot = if pt_in(&d.close_rect(), x, y) {
            Some(HOT_CLOSE)
        } else if pt_in(&d.pin_rect(), x, y) {
            Some(HOT_PIN)
        } else {
            (0..d.ws.len()).find(|&i| d.visible(i) && matches!(d.ws[i].kind, Kind::Button { .. }) && pt_in(&d.px_rect(i), x, y))
        };
        if hot != d.hot {
            d.hot = hot;
            d.inv();
        }
        let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: d.hwnd, dwHoverTime: 0 };
        TrackMouseEvent(&mut tme);
    }
}

unsafe fn mouse_up(d: &mut Dialog, x: i32, y: i32) {
    if d.size_drag.take().is_some() {
        ReleaseCapture();
        return;
    }
    if d.pin_down {
        d.pin_down = false;
        ReleaseCapture();
        if pt_in(&d.pin_rect(), x, y) {
            d.pin_on = !d.pin_on;
            d.fire(Ev::Click(ID_PIN));
        }
        d.inv();
        return;
    }
    if d.close_down {
        d.close_down = false;
        ReleaseCapture();
        d.inv();
        if pt_in(&d.close_rect(), x, y) {
            d.fire(Ev::Click(ID_CANCEL));
        }
        return;
    }
    if let Some(i) = d.pressed.take() {
        ReleaseCapture();
        d.inv();
        if pt_in(&d.px_rect(i), x, y) {
            d.click(i);
        }
        return;
    }
    if d.drag.take().is_some() || d.sb_drag.take().is_some() {
        ReleaseCapture();
    }
}

unsafe fn list_thumb(d: &Dialog, i: usize) -> (RECT, i32) {
    let (inner, _, vis, _) = d.list_metrics(i);
    let sbw = app().px(16);
    let (n, top) = if let Kind::List { items, top, .. } = &d.ws[i].kind { (items.len(), *top) } else { (0, 0) };
    let track = rc(inner.right - sbw, inner.top + sbw, inner.right, inner.bottom - sbw);
    let th = rh(&track);
    let tsize = ((th as f64 * vis as f64 / n.max(1) as f64) as i32).clamp(app().px(8), th);
    let maxtop = n.saturating_sub(vis).max(1);
    let ty = track.top + ((th - tsize) as f64 * top as f64 / maxtop as f64) as i32;
    (rc(track.left, ty, track.right, ty + tsize), th)
}

unsafe fn paint(d: &Dialog, hdc: HDC) {
    let a = app();
    let k = a.k;
    let mut cr = std::mem::zeroed::<RECT>();
    GetClientRect(d.hwnd, &mut cr);
    let b = begin_buf(hdc, cr.right, cr.bottom);
    let dc = b.dc;
    if skin::blue() {
        paint_blue(d, dc, &cr);
        b.finish();
        return;
    }
    fill(dc, &cr, FACE);
    window_frame(dc, &cr, k);
    let close_down = d.close_down && d.close_inside;
    let pin_shown = d.pin_on != (d.pin_down && d.pin_inside);
    let mut btns: Vec<(RECT, &[&str], bool)> = Vec::new();
    if d.pin_btn {
        btns.push((d.pin_rect(), icons::CAP_PIN, pin_shown));
    }
    btns.push((d.close_rect(), icons::CAP_CLOSE, close_down));
    caption(dc, &d.title_rect(), &d.title, d.active, &btns, k, a.font_bold, false);
    let old = SelectObject(dc, a.font as HGDIOBJ);
    for i in 0..d.ws.len() {
        if !d.visible(i) {
            continue;
        }
        let w = &d.ws[i];
        let r = d.px_rect(i);
        let focused = d.focus == Some(i) && GetFocus() == d.hwnd;
        match &w.kind {
            Kind::Button { def } => {
                let is_pressed = d.pressed == Some(i) && d.inside;
                let focus_btn = d.focus.map(|f| matches!(d.ws[f].kind, Kind::Button { .. })).unwrap_or(false);
                let framed = (d.focus == Some(i)) || (*def && !focus_btn);
                fill(dc, &r, FACE);
                let mut br = r;
                if framed {
                    ring(dc, &r, BLACK, BLACK, k);
                    br = deflate(&r, k);
                }
                if is_pressed {
                    pressed(dc, &br, k);
                } else {
                    raised(dc, &br, k);
                }
                let off = if is_pressed { k } else { 0 };
                let tr_ = offset(&r, off, off);
                let fmt = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
                if w.enabled {
                    text(dc, &w.text, &tr_, fmt, BLACK);
                } else {
                    text_embossed(dc, &w.text, &tr_, fmt, k);
                }
                if focused {
                    let fr = deflate(&br, 2 * k + k);
                    let fr = offset(&fr, off, off);
                    SetTextColor(dc, BLACK);
                    SetBkColor(dc, FACE);
                    DrawFocusRect(dc, &fr);
                }
            }
            Kind::Check(v) | Kind::Radio(v, _) => {
                let bs = a.px(13);
                let by = r.top + (rh(&r) - bs) / 2;
                let is_pressed = d.pressed == Some(i) && d.inside;
                if let Kind::Check(_) = w.kind {
                    let bx = rc(r.left, by, r.left + bs, by + bs);
                    fill(dc, &bx, if is_pressed || !w.enabled { FACE } else { WHITE });
                    sunken(dc, &bx, k);
                    if *v {
                        let (gw, gh) = pix_size(icons::CHECK);
                        pixmap(dc, icons::CHECK, bx.left + (bs - gw * k) / 2, bx.top + (bs - gh * k) / 2, k, if w.enabled { BLACK } else { SHADOW });
                    }
                } else {
                    let rk = (bs / 12).max(1);
                    let rx = r.left;
                    let ry = r.top + (rh(&r) - 12 * rk) / 2;
                    let face = if is_pressed || !w.enabled { FACE } else { WHITE };
                    pixmap_c(dc, icons::RADIO, rx, ry, rk, &|c| match c {
                        b'd' => Some(SHADOW),
                        b'k' => Some(DKSHADOW),
                        b'w' => Some(if c == b'w' { face } else { WHITE }),
                        b'l' => Some(LIGHT),
                        _ => None,
                    });
                    // the outer white edge must stay white even when the face is grey
                    if *v {
                        pixmap(dc, icons::RADIO_DOT, rx + 4 * rk, ry + 4 * rk, rk, if w.enabled { BLACK } else { SHADOW });
                    }
                }
                let tr_ = rc(r.left + bs + a.px(5), r.top, r.right, r.bottom);
                let fmt = DT_LEFT | DT_VCENTER | DT_SINGLELINE;
                if w.enabled {
                    text(dc, &w.text, &tr_, fmt, BLACK);
                } else {
                    text_embossed(dc, &w.text, &tr_, fmt, k);
                }
                if focused {
                    let (tw, th) = text_size(dc, &w.text, 0);
                    let fy = r.top + (rh(&r) - th) / 2;
                    let fr = rc(tr_.left - k, fy - k, tr_.left + tw + 2 * k, fy + th + k);
                    SetTextColor(dc, BLACK);
                    SetBkColor(dc, FACE);
                    DrawFocusRect(dc, &fr);
                }
            }
            Kind::Label(fmt) => {
                if w.enabled {
                    text(dc, &w.text, &r, *fmt, BLACK);
                } else {
                    text_embossed(dc, &w.text, &r, *fmt, k);
                }
            }
            Kind::Group => {
                let (tw, th) = text_size(dc, &w.text, DT_NOPREFIX);
                let fr = rc(r.left, r.top + th / 2, r.right, r.bottom);
                etched_rect(dc, &fr, k);
                if !w.text.is_empty() {
                    let lr = rc(r.left + a.px(6), r.top, r.left + a.px(6) + tw + a.px(4), r.top + th);
                    fill(dc, &lr, FACE);
                    text(dc, &w.text, &lr, DT_CENTER | DT_SINGLELINE | DT_NOPREFIX, BLACK);
                }
            }
            Kind::Slider { min, max, val } => {
                let (r, x0, x1) = d.slider_geom(i);
                let cy = r.top + rh(&r) / 2;
                let track = rc(r.left, cy - 2 * k, r.right, cy + 2 * k);
                sunken(dc, &track, k);
                fillr(dc, track.left + 2 * k, track.top + 2 * k, track.right - 2 * k, track.bottom - 2 * k, BLACK);
                let t = if max > min { (*val - *min) as f64 / (*max - *min) as f64 } else { 0.0 };
                let tx = x0 + ((x1 - x0) as f64 * t).round() as i32;
                let tw = a.px(11);
                let th = a.px(20).min(rh(&r));
                let thumb = rc(tx - tw / 2, cy - th / 2, tx - tw / 2 + tw, cy - th / 2 + th);
                fill(dc, &thumb, FACE);
                raised(dc, &thumb, k);
                if focused {
                    SetTextColor(dc, BLACK);
                    SetBkColor(dc, FACE);
                    DrawFocusRect(dc, &deflate(&r, -k));
                }
                let _ = w;
            }
            Kind::Edit { .. } => {
                fill(dc, &r, WHITE);
                sunken(dc, &r, k);
            }
            Kind::Combo { items, sel } => {
                fill(dc, &r, if w.enabled { WHITE } else { FACE });
                sunken(dc, &r, k);
                let inner = deflate(&r, 2 * k);
                let bw = a.px(16).min(rw(&inner));
                let btn = rc(inner.right - bw, inner.top, inner.right, inner.bottom);
                fill(dc, &btn, FACE);
                raised(dc, &btn, k);
                pixmap_center(dc, icons::ARROW_DOWN, &btn, k, w.enabled, 0);
                let field = rc(inner.left + k, inner.top + k, btn.left - k, inner.bottom - k);
                let t = sel.and_then(|s| items.get(s)).cloned().unwrap_or_default();
                let fmt = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_PATH_ELLIPSIS;
                let tr_ = rc(field.left + a.px(2), field.top, field.right - a.px(1), field.bottom);
                if focused && w.enabled {
                    fill(dc, &field, NAVY);
                    text(dc, &t, &tr_, fmt, WHITE);
                    SetTextColor(dc, WHITE);
                    SetBkColor(dc, NAVY);
                    DrawFocusRect(dc, &field);
                } else if w.enabled {
                    text(dc, &t, &tr_, fmt, BLACK);
                } else {
                    text_embossed(dc, &t, &tr_, fmt, k);
                }
            }
            Kind::Tabs { labels, sel } => {
                let trs = d.tab_rects(i, dc);
                let th = tab_h();
                let page = rc(r.left, r.top + th, r.right, r.bottom);
                fill(dc, &page, FACE);
                ring(dc, &page, HILITE, DKSHADOW, k);
                ring(dc, &deflate(&page, k), FACE, SHADOW, k);
                for (t, tr0) in trs.iter().enumerate() {
                    let is_sel = t == *sel;
                    let tr_ = if is_sel { rc(tr0.left - a.px(2), tr0.top - a.px(2), tr0.right + a.px(2), tr0.bottom + k) } else { *tr0 };
                    fill(dc, &rc(tr_.left, tr_.top, tr_.right, tr_.bottom), FACE);
                    // left + top highlight with clipped corners
                    fillr(dc, tr_.left, tr_.top + 2 * k, tr_.left + k, tr_.bottom, HILITE);
                    fillr(dc, tr_.left + k, tr_.top + k, tr_.left + 2 * k, tr_.top + 2 * k, HILITE);
                    fillr(dc, tr_.left + 2 * k, tr_.top, tr_.right - 2 * k, tr_.top + k, HILITE);
                    // right shadow
                    fillr(dc, tr_.right - 2 * k, tr_.top + k, tr_.right - k, tr_.top + 2 * k, DKSHADOW);
                    fillr(dc, tr_.right - k, tr_.top + 2 * k, tr_.right, tr_.bottom, DKSHADOW);
                    fillr(dc, tr_.right - 2 * k, tr_.top + 2 * k, tr_.right - k, tr_.bottom, SHADOW);
                    if !is_sel {
                        fillr(dc, tr_.left, tr_.bottom, tr_.right, tr_.bottom + k, HILITE);
                    }
                    let txt = offset(&rc(tr_.left, tr_.top, tr_.right, tr_.bottom), 0, if is_sel { -k } else { 0 });
                    text(dc, &labels[t], &txt, DT_CENTER | DT_VCENTER | DT_SINGLELINE, BLACK);
                    if is_sel && focused {
                        let (tw, tth) = text_size(dc, &labels[t], 0);
                        let cx = (txt.left + txt.right) / 2;
                        let cy = (txt.top + txt.bottom) / 2;
                        SetTextColor(dc, BLACK);
                        SetBkColor(dc, FACE);
                        DrawFocusRect(dc, &rc(cx - tw / 2 - 2 * k, cy - tth / 2 - k, cx + tw / 2 + 2 * k, cy + tth / 2 + k));
                    }
                }
            }
            Kind::Pixmap { rows, scale } => {
                pixmap_c(dc, rows, r.left, r.top, a.px(*scale).max(1) / 1, &icons::app_color);
            }
            Kind::List { items, sel, top, cur } => {
                let (inner, row_h, vis, sb) = d.list_metrics(i);
                fill(dc, &r, WHITE);
                sunken(dc, &r, k);
                let sbw = if sb { a.px(16) } else { 0 };
                let rows_right = inner.right - sbw;
                let bold = a.font_list_bold;
                SelectObject(dc, a.font_list as HGDIOBJ);
                for (n, item) in items.iter().enumerate().skip(*top).take(vis) {
                    let y = inner.top + (n - *top) as i32 * row_h;
                    let rr = rc(inner.left, y, rows_right, y + row_h);
                    let is_sel = *sel == Some(n);
                    if is_sel {
                        fill(dc, &rr, NAVY);
                    }
                    let is_cur = *cur == Some(n);
                    if is_cur {
                        SelectObject(dc, bold as HGDIOBJ);
                    }
                    let label = format!("{}. {}", n + 1, item);
                    let color = if is_sel { WHITE } else if is_cur { rgb(0, 0, 255) } else { BLACK };
                    text(dc, &label, &rc(rr.left + a.px(3), rr.top, rr.right - a.px(2), rr.bottom), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS, color);
                    if is_cur {
                        SelectObject(dc, a.font_list as HGDIOBJ);
                    }
                    if is_sel && focused {
                        SetTextColor(dc, WHITE);
                        SetBkColor(dc, NAVY);
                        DrawFocusRect(dc, &rr);
                    }
                }
                // the bigger list font must not leak into the widgets painted after the list
                SelectObject(dc, a.font as HGDIOBJ);
                if sb {
                    let up = rc(inner.right - sbw, inner.top, inner.right, inner.top + sbw);
                    let down = rc(inner.right - sbw, inner.bottom - sbw, inner.right, inner.bottom);
                    let track = rc(up.left, up.bottom, up.right, down.top);
                    fill_dither(dc, &track);
                    for (br, g) in [(up, icons::ARROW_UP), (down, icons::ARROW_DOWN)] {
                        fill(dc, &br, FACE);
                        raised(dc, &br, k);
                        pixmap_center(dc, g, &br, k, true, 0);
                    }
                    let (thumb, _) = list_thumb(d, i);
                    fill(dc, &thumb, FACE);
                    raised(dc, &thumb, k);
                }
            }
        }
    }
    SelectObject(dc, old);
    b.finish();
}

/// Retro question box with Yes / No (keys Y / N, Enter = Yes, Esc = No); true for Yes.
pub unsafe fn confirm(owner: HWND, title: &str, msg: &str) -> bool {
    let lines = msg.lines().count().max(1) as i32;
    let h = (24 + lines * line_h() + 44).max(96);
    let mut d = Dialog::new(title, 320, h);
    d.pixmap(icons::APP, 2, 14, 14);
    d.label(0, msg, 56, 16, 250, lines * line_h() + 10);
    d.button(ID_OK, crate::i18n::tr("&Yes", "是(&Y)"), 320 / 2 - 80, h - 32, 75, 23, true);
    d.button(ID_CANCEL, crate::i18n::tr("&No", "否(&N)"), 320 / 2 + 5, h - 32, 75, 23, false);
    let a = app();
    a.modal += 1;
    let d = run_modal(owner, d);
    app().modal -= 1;
    d.result == ID_OK
}

/// Simple retro message box with an OK button.
pub unsafe fn msgbox(owner: HWND, title: &str, msg: &str) {
    let lines = msg.lines().count().max(1) as i32;
    let h = 24 + lines * line_h() + 44;
    let mut d = Dialog::new(title, 320, h.max(96));
    d.pixmap(icons::APP, 2, 14, 14);
    d.label(0, msg, 56, 16, 250, lines * line_h() + 10);
    let bx = (320 - 75) / 2;
    d.button(ID_OK, "OK", bx, h.max(96) - 32, 75, 23, true);
    run_modal(owner, d);
}

unsafe fn paint_blue(d: &Dialog, dc: HDC, cr: &RECT) {
    let a = app();
    let k = a.k;
    fill(dc, cr, skin::BG);
    let close_down = d.close_down && d.close_inside;
    let pin_shown = d.pin_on != (d.pin_down && d.pin_inside);
    let mut btns: Vec<(RECT, &str, bool, bool, bool)> = Vec::new();
    if d.pin_btn {
        btns.push((d.pin_rect(), skin::ico::PIN, false, d.hot == Some(HOT_PIN), pin_shown));
    }
    btns.push((d.close_rect(), skin::ico::WIN_CLOSE, close_down, d.hot == Some(HOT_CLOSE), false));
    let t = d.title_rect();
    skin::caption(dc, &t, &d.title, d.active, &btns, a.font_bold, None, a.px(12));
    fillr(dc, t.left, t.bottom - k, t.right, t.bottom, skin::LINE);
    ring(dc, cr, skin::EDGE, skin::EDGE, k);

    let old = SelectObject(dc, a.font as HGDIOBJ);
    for i in 0..d.ws.len() {
        if !d.visible(i) {
            continue;
        }
        let w = &d.ws[i];
        let r = d.px_rect(i);
        let focused = d.focus == Some(i) && GetFocus() == d.hwnd;
        let down = d.pressed == Some(i) && d.inside;
        let fg = if w.enabled { skin::TEXT } else { skin::OFF_TEXT };
        let field = |on: bool| Some((if on { skin::STRONG } else { skin::EDGE }, k));
        match &w.kind {
            Kind::Button { def } => {
                let st = skin::Btn { off: !w.enabled, hot: d.hot == Some(i), down, on: *def, focus: focused };
                let c = skin::button(dc, &r, a.px(6), k, st);
                text(dc, &w.text, &r, DT_CENTER | DT_VCENTER | DT_SINGLELINE, c);
            }
            Kind::Check(v) | Kind::Radio(v, _) => {
                let bs = a.px(15);
                let by = r.top + (rh(&r) - bs) / 2;
                let bx = rc(r.left, by, r.left + bs, by + bs);
                let (face, line) = match (w.enabled, *v) {
                    (false, _) => (skin::OFF_BG, skin::OFF_LINE),
                    (_, true) => (skin::STRONG, skin::STRONG),
                    _ => (if down { skin::DOWN } else { skin::CARD }, skin::EDGE),
                };
                let mark = if w.enabled { skin::CARD } else { skin::OFF_TEXT };
                if matches!(w.kind, Kind::Check(_)) {
                    skin::round(dc, &bx, a.px(4), Some(face), Some((line, k)));
                    if *v {
                        skin::icon(dc, skin::ico::CHECK, &bx, bs, mark);
                    }
                } else {
                    skin::round(dc, &bx, bs, Some(face), Some((line, k)));
                    if *v {
                        let q = (bs - a.px(5)) / 2;
                        skin::round(dc, &deflate(&bx, q), bs, Some(mark), None);
                    }
                }
                let tr_ = rc(r.left + bs + a.px(6), r.top - k, r.right, r.bottom + k);
                text(dc, &w.text, &tr_, DT_LEFT | DT_VCENTER | DT_SINGLELINE, fg);
                if focused {
                    let (tw, _) = text_size(dc, &w.text, 0);
                    fillr(dc, tr_.left, r.bottom, tr_.left + tw, r.bottom + k, skin::STRONG);
                }
            }
            Kind::Label(fmt) => text(dc, &w.text, &rc(r.left, r.top, r.right, r.bottom + a.px(2)), *fmt, fg),
            Kind::Group => {
                if rh(&r) <= a.px(6) {
                    // a group without height is used as a separator
                    fillr(dc, r.left, r.top + a.px(2), r.right, r.top + a.px(2) + k, skin::LINE);
                    continue;
                }
                let (tw, th) = text_size(dc, &w.text, DT_NOPREFIX);
                skin::round(dc, &rc(r.left, r.top + th / 2, r.right, r.bottom), a.px(7), None, Some((skin::LINE, k)));
                if !w.text.is_empty() {
                    let lr = rc(r.left + a.px(8), r.top, r.left + a.px(8) + tw + a.px(8), r.top + th);
                    fill(dc, &lr, skin::BG);
                    text(dc, &w.text, &lr, DT_CENTER | DT_SINGLELINE | DT_NOPREFIX, skin::HEAD);
                }
            }
            Kind::Slider { min, max, val } => {
                let (r, x0, x1) = d.slider_geom(i);
                let t = if max > min { (*val - *min) as f64 / (*max - *min) as f64 } else { 0.0 };
                let x = x0 + ((x1 - x0) as f64 * t).round() as i32;
                skin::slider(dc, &r, x, a.px(6), a.px(14), k, true, focused);
            }
            Kind::Edit { .. } => skin::round(dc, &r, a.px(4), Some(skin::CARD), field(d.focus == Some(i))),
            Kind::Combo { items, sel } => {
                skin::round(dc, &r, a.px(6), Some(if w.enabled { skin::CARD } else { skin::OFF_BG }), field(focused));
                let arrow = rc(r.right - a.px(22), r.top, r.right - a.px(2), r.bottom);
                skin::icon(dc, skin::ico::ARROW_DOWN, &arrow, a.px(16), if w.enabled { skin::DIM } else { skin::OFF_TEXT });
                let t = sel.and_then(|s| items.get(s)).cloned().unwrap_or_default();
                text(dc, &t, &rc(r.left + a.px(8), r.top, arrow.left, r.bottom), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_PATH_ELLIPSIS, fg);
            }
            Kind::Tabs { labels, sel } => {
                let y = r.top + tab_h();
                skin::round(dc, &rc(r.left, y, r.right, r.bottom), a.px(7), None, Some((skin::LINE, k)));
                for (t, tr_) in d.tab_rects(i, dc).iter().enumerate() {
                    let on = t == *sel;
                    if on {
                        fillr(dc, tr_.left + a.px(6), y - k, tr_.right - a.px(6), y - k + a.px(3), skin::STRONG);
                    }
                    text(dc, &labels[t], tr_, DT_CENTER | DT_VCENTER | DT_SINGLELINE, if on { skin::TEXT } else { skin::DIM });
                }
            }
            Kind::Pixmap { .. } => skin::app_tile(dc, &r, rw(&r)),
            Kind::List { items, sel, top, cur } => {
                skin::round(dc, &r, a.px(6), Some(skin::CARD), field(false));
                let (inner, row_h, vis, sb) = d.list_metrics(i);
                let sbw = if sb { a.px(16) } else { 0 };
                SelectObject(dc, a.font_list as HGDIOBJ);
                for (n, item) in items.iter().enumerate().skip(*top).take(vis) {
                    let y = inner.top + (n - *top) as i32 * row_h;
                    let rr = rc(inner.left + k, y, inner.right - sbw - k, y + row_h);
                    let (is_sel, is_cur) = (*sel == Some(n), *cur == Some(n));
                    if is_sel || is_cur {
                        skin::round(dc, &rr, a.px(4), Some(if is_sel { skin::SELECT } else { skin::BG }), None);
                    }
                    if is_cur {
                        SelectObject(dc, a.font_list_bold as HGDIOBJ);
                    }
                    let fmt = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
                    let c = if is_cur { skin::LINK } else { skin::TEXT };
                    text(dc, &format!("{}. {}", n + 1, item), &rc(rr.left + a.px(6), rr.top, rr.right - a.px(4), rr.bottom), fmt, c);
                    if is_cur {
                        SelectObject(dc, a.font_list as HGDIOBJ);
                    }
                }
                SelectObject(dc, a.font as HGDIOBJ);
                if sb {
                    let x = inner.right - sbw;
                    skin::icon(dc, skin::ico::ARROW_UP, &rc(x, inner.top, inner.right, inner.top + sbw), a.px(14), skin::DIM);
                    skin::icon(dc, skin::ico::ARROW_DOWN, &rc(x, inner.bottom - sbw, inner.right, inner.bottom), a.px(14), skin::DIM);
                    let (t, _) = list_thumb(d, i);
                    let c = if d.sb_drag.is_some() { skin::EDGE } else { skin::THUMB };
                    skin::round(dc, &rc(t.left + a.px(4), t.top, t.right - a.px(4), t.bottom), a.px(4), Some(c), None);
                }
            }
        }
    }
    SelectObject(dc, old);
}
