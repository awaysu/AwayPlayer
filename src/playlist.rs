//! Modeless playlist window.
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::HWND;

use crate::app::app;
use crate::dialog::{self, Dialog, Ev, ID_CANCEL};
use crate::i18n::tr;
use crate::util::*;

const LIST: u32 = 10;
const ADD: u32 = 11;
const REMOVE: u32 = 12;
const CLEAR: u32 = 13;
const UP: u32 = 14;
const DOWN: u32 = 15;

fn items() -> Vec<String> {
    app().playlist.iter().map(|p| file_name(p)).collect()
}

pub fn toggle() {
    unsafe {
        let a = app();
        if !a.playlist_wnd.is_null() {
            windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(a.playlist_wnd);
            a.playlist_wnd = null_mut();
            a.fs_auto_playlist = false;
            closed();
            return;
        }
        let mut d = Dialog::new(tr("Playlist", "播放清單"), 360, 330);
        d.vresize = true;
        d.click_activates = true;
        d.pin_btn = true;
        d.pin_on = a.playlist_pin;
        d.pinned = a.fullscreen;
        d.list(LIST, 6, 6, 348, 284).vanchor = 1;
        let bw = 66;
        let labels = [(ADD, tr("&Add...", "加入(&A)...")), (REMOVE, tr("&Remove", "移除(&R)")), (CLEAR, tr("&Clear", "清除(&C)")), (UP, tr("&Up", "上移(&U)")), (DOWN, tr("&Down", "下移(&D)"))];
        for (i, (id, l)) in labels.iter().enumerate() {
            d.button(*id, l, 6 + i as i32 * (bw + 4), 298, bw, 23, false).vanchor = 2;
        }
        d.set_list(LIST, items(), a.cur);
        d.on(|d, e| {
            let a = app();
            match e {
                Ev::Click(dialog::ID_PIN) => {
                    a.playlist_pin = d.pin_on;
                    if a.fullscreen {
                        // unpinning an open fullscreen playlist makes it auto-hide again
                        a.fs_auto_playlist = !d.pin_on;
                    }
                }
                Ev::Activate(LIST) => {
                    // a single click plays the entry; the selection is cleared so the
                    // now-playing entry shows in blue bold
                    if let Some(i) = d.list_sel(LIST) {
                        d.set_list_sel(LIST, None);
                        a.play_index(i);
                    }
                }
                Ev::Click(ADD) => {
                    let before = a.playlist.len();
                    let cur = a.cur;
                    let loaded = a.loaded;
                    let old = a.playlist.clone();
                    crate::dialogs::open_file();
                    // open_file replaces the playlist; turn it into an append when something was playing
                    let a = app();
                    if loaded && before > 0 && a.playlist != old {
                        let added: Vec<String> = a.playlist.clone();
                        let mut merged = old;
                        merged.extend(added);
                        a.playlist = merged;
                        a.cur = Some(before + a.cur.unwrap_or(0));
                        let _ = cur;
                    }
                    refresh();
                }
                Ev::Click(REMOVE) => {
                    if let Some(i) = d.list_sel(LIST) {
                        if i < a.playlist.len() {
                            a.playlist.remove(i);
                            a.cur = match a.cur {
                                Some(c) if c == i => None,
                                Some(c) if c > i => Some(c - 1),
                                c => c,
                            };
                            d.set_list(LIST, items(), a.cur);
                            a.inv_all();
                        }
                    }
                }
                Ev::Click(CLEAR) => {
                    a.playlist.clear();
                    a.cur = None;
                    d.set_list(LIST, vec![], None);
                    d.set_list_sel(LIST, None);
                    a.inv_all();
                }
                Ev::Click(UP) | Ev::Click(DOWN) => {
                    // move to the previous / next entry and play it right away
                    let base = d.list_sel(LIST).or(a.cur);
                    let target = match (base, matches!(e, Ev::Click(UP))) {
                        (Some(i), true) => i.checked_sub(1),
                        (Some(i), false) => Some(i + 1),
                        (None, _) => Some(0),
                    };
                    if let Some(j) = target.filter(|&j| j < a.playlist.len()) {
                        // clear the selection so the now-playing entry shows in blue bold
                        d.set_list_sel(LIST, None);
                        a.play_index(j);
                    }
                }
                Ev::Click(ID_CANCEL) => {
                    a.playlist_wnd = null_mut();
                    a.fs_auto_playlist = false;
                    d.close(ID_CANCEL);
                    closed();
                }
                _ => {}
            }
        });
        a.playlist_wnd = dialog::show_modeless(a.hwnd, d);
        if a.fullscreen {
            a.apply_layout(); // shrinks the video and pins the playlist on the right
        } else {
            reposition();
        }
        a.inv_panel();
    }
}

/// After the playlist window went away: give the video its full width back in fullscreen.
unsafe fn closed() {
    let a = app();
    if a.fullscreen {
        a.apply_layout();
    }
    a.inv_panel();
}

/// Default placement: beside the main window with the same height as the video area,
/// or inside the video area on the right side while in fullscreen.
pub fn reposition() {
    unsafe {
        let a = app();
        if a.playlist_wnd.is_null() {
            return;
        }
        let l = a.layout();
        let mut p1 = windows_sys::Win32::Foundation::POINT { x: l.video_outer.left, y: l.video_outer.top };
        let mut p2 = windows_sys::Win32::Foundation::POINT { x: l.video_outer.right, y: l.video_outer.bottom };
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(a.hwnd, &mut p1);
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(a.hwnd, &mut p2);
        let video = rc(p1.x, p1.y, p2.x, p2.y);
        if let Some(d) = dialog::from_hwnd(a.playlist_wnd) {
            d.pinned = a.fullscreen;
        }
        if a.fullscreen {
            // pinned to the right of the (shrunken) video, same height as the video area
            let mut pr = empty();
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(a.playlist_wnd, &mut pr);
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
                a.playlist_wnd,
                windows_sys::Win32::UI::WindowsAndMessaging::HWND_TOP,
                video.right,
                video.top,
                rw(&pr),
                rh(&video),
                windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE,
            );
            // keep the fullscreen window in front so the taskbar does not pop up
            if windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == a.playlist_wnd {
                windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(a.hwnd);
            }
        } else if !dock(a.hwnd, a.playlist_wnd, &video) {
            let mut pr = empty();
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(a.playlist_wnd, &mut pr);
            let w = rw(&pr);
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
                a.playlist_wnd,
                windows_sys::Win32::UI::WindowsAndMessaging::HWND_TOP,
                video.right - w,
                video.top,
                w,
                rh(&video),
                windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE,
            );
        }
    }
}

/// Place the playlist next to the main window (right side, or left if there is no room).
unsafe fn dock(main: HWND, pl: HWND, video: &windows_sys::Win32::Foundation::RECT) -> bool {
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let (mut mr, mut pr) = (empty(), empty());
    GetWindowRect(main, &mut mr);
    GetWindowRect(pl, &mut pr);
    let hm = MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(hm, &mut mi);
    let w = rw(&pr);
    let x = if mr.right + w <= mi.rcWork.right {
        mr.right
    } else if mr.left - w >= mi.rcWork.left {
        mr.left - w
    } else {
        return false;
    };
    let h = rh(video).min(rh(&mi.rcWork));
    let y = video.top.clamp(mi.rcWork.top, (mi.rcWork.bottom - h).max(mi.rcWork.top));
    SetWindowPos(pl, std::ptr::null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    true
}

/// Refresh the list contents after the playlist or current item changed.
pub fn refresh() {
    unsafe {
        let a = app();
        if let Some(d) = dialog::from_hwnd(a.playlist_wnd) {
            d.set_list(LIST, items(), a.cur);
        } else {
            a.playlist_wnd = null_mut();
        }
    }
}

/// Recreate the window (e.g. after a language change).
pub fn rebuild() {
    if !app().playlist_wnd.is_null() {
        toggle();
        toggle();
    }
}

