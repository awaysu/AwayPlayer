#![allow(dead_code)]
use std::cmp::Ordering;
use windows_sys::Win32::Foundation::{LPARAM, RECT};

pub fn wz(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
pub fn ws(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
pub fn from_wide(b: &[u16]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf16_lossy(&b[..n])
}
pub fn x_of(lp: LPARAM) -> i32 {
    (lp as usize & 0xFFFF) as u16 as i16 as i32
}
pub fn y_of(lp: LPARAM) -> i32 {
    ((lp as usize >> 16) & 0xFFFF) as u16 as i16 as i32
}
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}
pub const fn rc(l: i32, t: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t, right: r, bottom: b }
}
pub fn empty() -> RECT {
    rc(0, 0, 0, 0)
}
pub fn pt_in(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}
pub fn deflate(r: &RECT, d: i32) -> RECT {
    rc(r.left + d, r.top + d, r.right - d, r.bottom - d)
}
pub fn offset(r: &RECT, dx: i32, dy: i32) -> RECT {
    rc(r.left + dx, r.top + dy, r.right + dx, r.bottom + dy)
}
pub fn rw(r: &RECT) -> i32 {
    r.right - r.left
}
pub fn rh(r: &RECT) -> i32 {
    r.bottom - r.top
}
pub fn is_empty(r: &RECT) -> bool {
    r.right <= r.left || r.bottom <= r.top
}

pub fn fmt_time(t: f64) -> String {
    let t = if t.is_finite() && t > 0.0 { t as i64 } else { 0 };
    format!("{:02}:{:02}:{:02}", t / 3600, (t / 60) % 60, t % 60)
}

/// Natural ("Explorer-like") comparison: "ep2" < "ep10".
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let si = i;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let na: String = a[si..i].iter().collect();
            let nb: String = b[sj..j].iter().collect();
            let ta = na.trim_start_matches('0');
            let tb = nb.trim_start_matches('0');
            if ta.len() != tb.len() {
                return ta.len().cmp(&tb.len());
            }
            if ta != tb {
                return ta.cmp(tb);
            }
        } else {
            if a[i] != b[j] {
                return a[i].cmp(&b[j]);
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

pub fn is_url(p: &str) -> bool {
    p.contains("://")
}

pub fn file_name(p: &str) -> String {
    let t = p.trim_end_matches(['\\', '/']);
    let name = t.rsplit(['\\', '/']).next().unwrap_or(t);
    if name.is_empty() { p.to_string() } else { name.to_string() }
}

pub fn parent_dir(p: &str) -> String {
    match p.rfind(['\\', '/']) {
        Some(i) => p[..i].to_string(),
        None => String::new(),
    }
}

pub fn ext_of(p: &str) -> String {
    let name = file_name(p);
    match name.rfind('.') {
        Some(i) => name[i + 1..].to_ascii_lowercase(),
        None => String::new(),
    }
}

pub const VIDEO_EXTS: &[&str] = &[
    "mp4", "m4v", "mkv", "avi", "mpg", "mpeg", "mpe", "m1v", "m2v", "dat", "vob", "ts", "m2ts", "mts",
    "wmv", "asf", "mov", "qt", "flv", "f4v", "webm", "ogv", "3gp", "3g2", "rm", "rmvb", "divx", "y4m",
];
pub const AUDIO_EXTS: &[&str] = &[
    "mp3", "mp2", "mpa", "wav", "flac", "aac", "m4a", "ogg", "oga", "opus", "wma", "ac3", "dts", "mka", "ape",
];

pub fn is_media(p: &str) -> bool {
    let e = ext_of(p);
    VIDEO_EXTS.contains(&e.as_str()) || AUDIO_EXTS.contains(&e.as_str())
}

pub fn scan_folder(dir: &str) -> Vec<String> {
    let mut v: Vec<String> = match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
            .map(|e| e.path().to_string_lossy().into_owned())
            .filter(|p| is_media(p))
            .collect(),
        Err(_) => Vec::new(),
    };
    v.sort_by(|a, b| natural_cmp(&file_name(a), &file_name(b)));
    v
}

pub fn exe_path() -> String {
    std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}
