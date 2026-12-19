//! Modeless playlist window, also used for edit mode (sorting files into six folders).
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

/// The playlist window is open (in either mode).
pub fn is_open() -> bool {
    !app().playlist_wnd.is_null()
}

/// The playlist window is open in edit mode.
pub fn edit_open() -> bool {
    is_open() && app().edit_mode
}

/// Playlist button / L: open the playlist (switching from edit mode), or close it.
pub fn toggle() {
    if is_open() && !app().edit_mode {
        close();
    } else {
        open(false);
    }
}

/// Edit mode button: open edit mode (switching from the playlist), or close it.
pub fn toggle_edit() {
    if edit_open() {
        close();
    } else {
        open(true);
        // nothing open yet: continue where the last editing session ended
        let a = app();
        if a.playlist.is_empty() {
            if let Some(p) = a.cfg.edit_last.first().cloned() {
                unsafe { resume_in(&parent_dir(&p)) };
            }
        }
    }
}

pub fn close() {
    unsafe {
        let a = app();
        if a.playlist_wnd.is_null() {
            return;
        }
        windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(a.playlist_wnd);
        a.playlist_wnd = null_mut();
        a.fs_auto_playlist = false;
        closed();
    }
}

/// Open the window in playlist or edit mode (replacing the other mode if it is open).
pub fn open(edit: bool) {
    unsafe {
        let a = app();
        if !a.playlist_wnd.is_null() {
            if a.edit_mode == edit {
                return;
            }
            windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(a.playlist_wnd);
            a.playlist_wnd = null_mut();
            a.fs_auto_playlist = false;
        }
        a.edit_mode = edit;
        let d = if edit { build_edit() } else { build_list() };
        a.playlist_wnd = dialog::show_modeless(a.hwnd, d);
        if a.fullscreen || a.maximized() {
            a.apply_layout(); // places the window on the right (and shrinks the video when pinned)
        } else {
            reposition();
        }
        a.inv_panel();
    }
}

/// Common window settings of both modes.
fn frame(title: &str, ch: i32) -> Box<Dialog> {
    let a = app();
    let mut d = Dialog::new(title, 360, ch);
    d.vresize = true;
    d.click_activates = true;
    d.pin_btn = true;
    d.pin_on = a.cfg.playlist_pin;
    d.pinned = a.fullscreen;
    d
}

/// Title-bar pin toggled (both modes).
unsafe fn pin_changed(d: &mut Dialog) {
    let a = app();
    a.cfg.playlist_pin = d.pin_on;
    a.cfg.save();
    if a.fullscreen {
        // unpinning an open fullscreen playlist makes it auto-hide again
        a.fs_auto_playlist = !d.pin_on;
    }
    if a.fullscreen || a.maximized() {
        // pinned: the video shrinks to the left; unpinned: the playlist floats over it
        a.apply_layout();
    }
}

/// Close button / Esc (both modes).
unsafe fn close_from(d: &mut Dialog) {
    let a = app();
    a.playlist_wnd = null_mut();
    a.fs_auto_playlist = false;
    d.close(ID_CANCEL);
    closed();
}

unsafe fn build_list() -> Box<Dialog> {
    let a = app();
    let mut d = frame(tr("Playlist", "播放清單"), 330);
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
            Ev::Click(dialog::ID_PIN) => pin_changed(d),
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
            Ev::Click(ID_CANCEL) => close_from(d),
            _ => {}
        }
    });
    d
}

/// After the playlist window went away: give the video its full width back.
unsafe fn closed() {
    let a = app();
    a.playlist_inside = false;
    if a.fullscreen || a.maximized() {
        a.apply_layout();
    }
    a.inv_panel();
}

/// Default placement: beside the main window with the same height as the video area,
/// or on the right side of the video area while maximized / in fullscreen
/// (pinned: beside the shrunken video; unpinned: floating over the video).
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
        let inside = a.fullscreen || a.maximized();
        let mut cr = empty();
        windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(a.hwnd, &mut cr);
        let shrunk = a.playlist_room(rw(&cr)) > 0;
        a.playlist_inside = inside;
        if let Some(d) = dialog::from_hwnd(a.playlist_wnd) {
            d.pinned = a.fullscreen || shrunk;
        }
        if inside {
            // right side of the video area, same height: beside the shrunken video when
            // pinned, floating over the video when not
            let mut pr = empty();
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(a.playlist_wnd, &mut pr);
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
                a.playlist_wnd,
                windows_sys::Win32::UI::WindowsAndMessaging::HWND_TOP,
                if shrunk { video.right } else { video.right - rw(&pr) },
                video.top,
                rw(&pr),
                rh(&video),
                windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE,
            );
            // keep the fullscreen window in front so the taskbar does not pop up
            if a.fullscreen && windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == a.playlist_wnd {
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
            if a.edit_mode {
                fill_edit(d);
            } else {
                d.set_list(LIST, items(), a.cur);
                if let Some(c) = a.cur {
                    d.list_show(LIST, c);
                }
            }
        } else {
            a.playlist_wnd = null_mut();
        }
    }
}

/// Recreate the window (e.g. after a language change).
pub fn rebuild() {
    if is_open() {
        let edit = app().edit_mode;
        close();
        open(edit);
    }
}


// ------------------------------------------------------------ edit mode

const VIEW: u32 = 20;
const RUN: u32 = 21;
/// category buttons: CAT + 1 ..= CAT + 6
const CAT: u32 = 30;
const DIRS: u32 = 40;
const NAMES: u32 = 41;
const RESET: u32 = 42;
/// view 7: every file of the original list
const VIEW_ALL: u8 = 7;

fn tags_path() -> std::path::PathBuf {
    crate::settings::data_dir().join("edit_records.txt")
}

/// Load the edit-mode records saved last time (files that no longer exist are dropped).
pub fn load_tags() {
    let a = app();
    let Ok(text) = std::fs::read_to_string(tags_path()) else { return };
    for line in text.lines() {
        let Some((n, path)) = line.split_once('\t') else { continue };
        let Ok(n) = n.trim().parse::<u8>() else { continue };
        if (1..=6).contains(&n) && std::path::Path::new(path).is_file() {
            a.tags.insert(path.to_string(), n);
        }
    }
}

/// Save the edit-mode records ("category<TAB>path" per line) so they survive a restart.
fn save_tags() {
    let a = app();
    let mut v: Vec<(&String, &u8)> = a.tags.iter().collect();
    v.sort();
    let text: String = v.iter().map(|(p, n)| format!("{n}\t{p}\r\n")).collect();
    let _ = if text.is_empty() { std::fs::remove_file(tags_path()).or(Ok::<(), std::io::Error>(())) } else { std::fs::write(tags_path(), text) };
}

/// Remember the playing file as the place to continue editing from.
pub fn remember() {
    let a = app();
    if !edit_open() {
        return;
    }
    if let Some(p) = a.cur.and_then(|i| a.playlist.get(i)).filter(|p| !is_url(p)).cloned() {
        if a.cfg.edit_last.first() != Some(&p) {
            a.cfg.set_edit_last(&p);
            a.cfg.save();
        }
    }
}

/// Open a folder at the file edited last there (gone: at the first file without a record).
/// Returns false when the folder has no playable files.
unsafe fn resume_in(dir: &str) -> bool {
    let a = app();
    let list = scan_folder(dir);
    if list.is_empty() {
        return false;
    }
    let last = a.cfg.edit_last_in(dir).and_then(|l| list.iter().position(|p| p.eq_ignore_ascii_case(l)));
    let at = last.or_else(|| list.iter().position(|p| tag_of(p) == 0)).unwrap_or(0);
    if a.cfg.remember_folder {
        a.cfg.last_folder = dir.to_string();
    }
    a.playlist = list;
    a.play_index(at);
    true
}

fn tag_of(path: &str) -> u8 {
    app().tags.get(path).copied().unwrap_or(0)
}

/// Playlist indices shown in the current view.
fn view_rows() -> Vec<usize> {
    let a = app();
    (0..a.playlist.len())
        .filter(|&i| {
            let t = tag_of(&a.playlist[i]);
            match a.edit_view {
                0 => t == 0,
                VIEW_ALL => true,
                n => t == n,
            }
        })
        .collect()
}

fn view_labels() -> Vec<String> {
    let a = app();
    let count = |n: u8| a.playlist.iter().filter(|p| tag_of(p) == n).count();
    let mut v = vec![format!("{} ({})", tr("Original folder", "原始路徑"), count(0))];
    for n in 1..=6u8 {
        v.push(format!("{} ({})", a.cfg.edit_names[n as usize - 1], count(n)));
    }
    v.push(format!("{} ({})", tr("All (original)", "全部(原始)"), a.playlist.len()));
    v
}

/// The folder the current list came from (first file's folder).
fn list_dir() -> String {
    let a = app();
    a.cur.and_then(|i| a.playlist.get(i)).or(a.playlist.first()).filter(|p| !is_url(p)).map(|p| parent_dir(p)).unwrap_or_default()
}

/// Category button text: the number (the 1-6 key), plus the name once it was renamed.
fn cat_label(n: u8) -> String {
    let name = &app().cfg.edit_names[n as usize - 1];
    if *name == n.to_string() { name.clone() } else { format!("{n}: {name}") }
}

/// Fill the edit-mode window from the current state.
unsafe fn fill_edit(d: &mut Dialog) {
    let a = app();
    let rows = view_rows();
    let names: Vec<String> = rows
        .iter()
        .map(|&i| {
            let p = &a.playlist[i];
            let t = tag_of(p);
            if a.edit_view == VIEW_ALL && t > 0 {
                format!("[{}] {}", a.cfg.edit_names[t as usize - 1], file_name(p))
            } else {
                file_name(p)
            }
        })
        .collect();
    let cur = a.cur.and_then(|c| rows.iter().position(|&i| i == c));
    d.set_list(LIST, names, cur);
    if let Some(c) = cur {
        d.list_show(LIST, c);
    }
    d.set_combo(VIEW, view_labels(), Some(a.edit_view as usize));
    let here = list_dir();
    let dirs = a.cfg.recent_dirs.clone();
    let sel = dirs.iter().position(|r| r.eq_ignore_ascii_case(&here));
    d.set_combo(DIRS, dirs, sel);
    for n in 1..=6u32 {
        d.set_text(CAT + n, &cat_label(n as u8));
        d.set_enabled(CAT + n, !a.playlist.is_empty() && a.cfg.edit_on[n as usize - 1]);
    }
}

unsafe fn build_edit() -> Box<Dialog> {
    let mut d = frame(tr("Edit Mode", "編輯模式"), 400);
    // Up / Down switch files, Left / Right seek, whatever widget has focus
    d.forward_arrows = true;
    // [recent folders ............ v]
    // list
    // [view ...................... v]
    // [Edit Names][Undo List][Run]
    // [4] [5] [6]
    // [1] [2] [3]
    d.combo(DIRS, 6, 6, 348, 22);
    d.list(LIST, 6, 34, 348, 250).vanchor = 1;
    d.combo(VIEW, 6, 290, 348, 23).vanchor = 2;
    let (gap, w) = (4, (348 - 2 * 4) / 3);
    let col = |k: i32| 6 + k * (w + gap);
    let last_w = 354 - col(2);
    let bw = |k: i32| if k == 2 { last_w } else { w };
    d.button(NAMES, tr("Edit &Names", "編輯名稱(&N)"), col(0), 317, bw(0), 23, false).vanchor = 2;
    d.button(RESET, tr("&Undo List", "清單復原(&U)"), col(1), 317, bw(1), 23, false).vanchor = 2;
    d.button(RUN, tr("&Run", "執行(&R)"), col(2), 317, bw(2), 23, false).vanchor = 2;
    for (first, y) in [(4u32, 344), (1u32, 371)] {
        for k in 0..3 {
            let n = first + k as u32;
            d.button(CAT + n, &n.to_string(), col(k), y, bw(k), 23, false).vanchor = 2;
        }
    }
    fill_edit(&mut d);
    d.on(|d, e| {
        let a = app();
        match e {
            Ev::Click(dialog::ID_PIN) => pin_changed(d),
            Ev::Activate(LIST) => {
                if let Some(i) = d.list_sel(LIST).and_then(|s| view_rows().get(s).copied()) {
                    d.set_list_sel(LIST, None);
                    a.play_index(i);
                }
            }
            Ev::Context(LIST, row) => row_menu(d, row),
            Ev::Change(VIEW) => {
                a.edit_view = d.combo_sel(VIEW).unwrap_or(0).min(VIEW_ALL as usize) as u8;
                d.set_list_sel(LIST, None);
                fill_edit(d);
            }
            Ev::Click(c) if (CAT + 1..=CAT + 6).contains(&c) => assign_in(d, (c - CAT) as u8),
            Ev::Change(DIRS) => {
                if let Some(dir) = d.combo_sel(DIRS).and_then(|s| a.cfg.recent_dirs.get(s).cloned()) {
                    if !dir.eq_ignore_ascii_case(&list_dir()) && !resume_in(&dir) {
                        a.open_folder(&dir); // reports the empty folder
                    }
                    fill_edit(d);
                }
            }
            Ev::Click(NAMES) => {
                edit_names();
                fill_edit(d);
            }
            Ev::Click(RESET) => {
                let q = tr("Clear all records of 1-6 and restore the list?", "要清除 1~6 的所有記錄，把清單復原嗎？");
                if dialog::confirm(a.hwnd, tr("Undo List", "清單復原"), q) {
                    let a = app();
                    a.tags.clear();
                    save_tags();
                    fill_edit(d);
                    a.lcd("LIST RESTORED");
                }
            }
            Ev::Click(RUN) => {
                run_moves();
                fill_edit(d);
            }
            Ev::Click(ID_CANCEL) => close_from(d),
            _ => {}
        }
    });
    d
}

/// Right click on a file recorded for 1-6: "Cancel" drops the record, so the file is back
/// in the original folder's list.
unsafe fn row_menu(d: &mut Dialog, row: usize) {
    let a = app();
    let Some(path) = view_rows().get(row).and_then(|&i| a.playlist.get(i)).cloned() else { return };
    if tag_of(&path) == 0 {
        return;
    }
    let mut pt = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt);
    d.set_list_sel(LIST, Some(row)); // shows which file the menu is for
    let pick = d.popup(vec![crate::menu::MItem::cmd(tr("&Cancel", "取消(&C)"), "", 1)], pt);
    d.set_list_sel(LIST, None);
    if pick.is_some() {
        app().tags.remove(&path);
        save_tags();
        fill_edit(d);
    }
}

/// Up / Down in edit mode: play the previous / next file of the current view.
pub fn step(dir: i32) {
    unsafe {
        let a = app();
        let rows = view_rows();
        let target = match a.cur {
            Some(c) => match rows.iter().position(|&i| i == c) {
                Some(p) => usize::try_from(p as i32 + dir).ok().and_then(|n| rows.get(n).copied()),
                // the playing file is not in this view: nearest file in that direction
                None if dir > 0 => rows.iter().find(|&&i| i > c).copied(),
                None => rows.iter().rev().find(|&&i| i < c).copied(),
            },
            None => rows.first().copied(),
        };
        if let Some(i) = target {
            if let Some(d) = dialog::from_hwnd(a.playlist_wnd) {
                d.set_list_sel(LIST, None);
            }
            a.play_index(i);
        }
    }
}

/// Key 1-6 while edit mode is open.
pub fn assign(n: u8) {
    unsafe {
        if let Some(d) = dialog::from_hwnd(app().playlist_wnd) {
            assign_in(d, n);
        }
    }
}

/// Record the selected file (else the playing one) for category n. When it was the playing
/// file, playback moves on to the next file of the current view.
unsafe fn assign_in(d: &mut Dialog, n: u8) {
    let a = app();
    if !a.cfg.edit_on[n as usize - 1] {
        a.lcd(&format!("{n}: OFF"));
        return;
    }
    let rows = view_rows();
    let Some(i) = d.list_sel(LIST).and_then(|s| rows.get(s).copied()).or(a.cur) else { return };
    let Some(path) = a.playlist.get(i).cloned() else { return };
    if is_url(&path) {
        return;
    }
    a.tags.insert(path, n);
    save_tags();
    remember();
    d.set_list_sel(LIST, None);
    a.lcd(&format!("> {}", a.cfg.edit_names[n as usize - 1]));
    if a.cur == Some(i) {
        let rows = view_rows();
        if let Some(&next) = rows.iter().find(|&&j| j > i).or(rows.iter().find(|&&j| j != i)) {
            a.play_index(next); // refreshes the window
            return;
        }
    }
    fill_edit(d);
}

/// Folder-name safe text: no reserved characters, no trailing dots or spaces.
fn safe_name(s: &str, fallback: &str) -> String {
    let t: String = s.trim().chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
    let t = t.trim_end_matches(['.', ' ']).to_string();
    if t.is_empty() { fallback.to_string() } else { t }
}

/// Edit Names: rename categories 1-6 (used as folder names by Run) and choose which of them
/// accept new records.
unsafe fn edit_names() {
    const W: i32 = 330;
    let a = app();
    let mut d = Dialog::new(tr("Edit Names", "編輯名稱"), W, 6 * 28 + 52);
    for i in 0..6 {
        let y = 12 + i as i32 * 28;
        d.label(0, &format!("{}:", i + 1), 12, y + 4, 22, 16);
        d.edit(100 + i as u32, &a.cfg.edit_names[i], 36, y, 212, 22, false, false);
        d.check(200 + i as u32, tr("Record", "開啟"), 258, y + 3, 64, a.cfg.edit_on[i]);
    }
    let by = 12 + 6 * 28 + 8;
    d.button(dialog::ID_OK, tr("OK", "確定"), W - 12 - 75 - 6 - 75, by, 75, 23, true);
    d.button(ID_CANCEL, tr("Cancel", "取消"), W - 12 - 75, by, 75, 23, false);
    // the edit boxes must be read on OK, before the window (and its edit boxes) goes away
    d.on(|d, e| match e {
        Ev::Click(dialog::ID_OK) => {
            let a = app();
            for i in 0..6 {
                a.cfg.edit_names[i] = safe_name(&d.text_of(100 + i as u32), &(i + 1).to_string());
                a.cfg.edit_on[i] = d.checked(200 + i as u32);
            }
            a.cfg.save();
            d.close(dialog::ID_OK);
        }
        Ev::Click(ID_CANCEL) => d.close(ID_CANCEL),
        _ => {}
    });
    crate::dialogs::modal(d);
}

/// Subtitle files that travel with a video (same name, subtitle extension).
fn sidecars(video: &str) -> Vec<String> {
    let dir = parent_dir(video);
    let name = file_name(video);
    let stem = match name.rfind('.') {
        Some(i) => name[..i].to_string(),
        None => name.clone(),
    };
    let Ok(rd) = std::fs::read_dir(&dir) else { return vec![] };
    rd.filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| {
            let fl = f.to_lowercase();
            let sl = stem.to_lowercase();
            fl.starts_with(&sl) && fl[sl.len()..].starts_with('.') && matches!(ext_of(f).as_str(), "srt" | "ass" | "ssa" | "sub" | "idx" | "vtt" | "smi" | "sup")
        })
        .map(|f| format!("{dir}\\{f}"))
        .collect()
}

/// Move with a few retries (the player may still be releasing the file).
fn move_file(from: &str, to: &str) -> std::io::Result<()> {
    let mut last = Ok(());
    for _ in 0..20 {
        last = std::fs::rename(from, to);
        if last.is_ok() {
            return last;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    last
}

/// Run: create the category folders next to the files and move the recorded files into them.
unsafe fn run_moves() {
    let a = app();
    let jobs: Vec<(String, u8)> = a.playlist.iter().filter(|p| !is_url(p)).map(|p| (p.clone(), tag_of(p))).filter(|j| j.1 > 0).collect();
    if jobs.is_empty() {
        dialog::msgbox(a.hwnd, tr("Edit Mode", "編輯模式"), tr("No files have been recorded to 1-6 yet.", "尚未有檔案記錄到 1~6。"));
        return;
    }
    let mut summary = String::new();
    for n in 1..=6u8 {
        let c = jobs.iter().filter(|j| j.1 == n).count();
        if c > 0 {
            summary.push_str(&format!("{} : {}\n", a.cfg.edit_names[n as usize - 1], c));
        }
    }
    let q = format!("{}\n{}", tr("Move the recorded files into these folders?", "要將記錄的檔案搬移到下列資料夾嗎？"), summary.trim_end());
    if !dialog::confirm(a.hwnd, tr("Run", "執行"), &q) {
        return;
    }
    let a = app();
    // the playing file cannot be moved while it is open
    let cur_path = a.cur.and_then(|i| a.playlist.get(i)).cloned();
    if cur_path.as_ref().map(|p| tag_of(p) > 0).unwrap_or(false) {
        a.close_file();
    }
    let mut moved: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for (path, n) in &jobs {
        let dest_dir = format!("{}\\{}", parent_dir(path), a.cfg.edit_names[*n as usize - 1]);
        let dest = format!("{}\\{}", dest_dir, file_name(path));
        let res = std::fs::create_dir_all(&dest_dir).and_then(|_| {
            if std::path::Path::new(&dest).exists() {
                Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "exists"))
            } else {
                Ok(())
            }
        });
        let subs = sidecars(path);
        match res.and_then(|_| move_file(path, &dest)) {
            Ok(()) => {
                for s in subs {
                    let to = format!("{}\\{}", dest_dir, file_name(&s));
                    if !std::path::Path::new(&to).exists() {
                        let _ = std::fs::rename(&s, &to);
                    }
                }
                moved.push(path.clone());
            }
            Err(e) => failed.push(format!("{}  ({})", file_name(path), e.kind())),
        }
    }
    // moved files leave the list; the rest keep their records
    for p in &moved {
        a.tags.remove(p);
    }
    save_tags();
    a.playlist.retain(|p| !moved.contains(p));
    a.cur = cur_path.and_then(|c| a.playlist.iter().position(|p| *p == c));
    a.inv_all();
    let mut msg = format!("{} {}", tr("Files moved:", "已搬移檔案："), moved.len());
    if !failed.is_empty() {
        msg.push_str(&format!("\n{} {}", tr("Could not move:", "無法搬移："), failed.len()));
        for f in failed.iter().take(8) {
            msg.push_str(&format!("\n  {f}"));
        }
    }
    dialog::msgbox(a.hwnd, tr("Run", "執行"), &msg);
}
