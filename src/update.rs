//! Check for updates: asks GitHub for the latest release of the project and compares
//! its tag with this build's version. The request runs on a worker thread; the result
//! comes back to the main window as WM_UPDATE.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::app::{app, WM_UPDATE};
use crate::dialog::{self, Dialog, Ev, ID_CANCEL};
use crate::i18n::tr;
use crate::icons;
use crate::util::*;

pub const REPO: &str = "awaysu/AwayPlayer";
pub const REPO_URL: &str = "https://github.com/awaysu/AwayPlayer";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub enum Outcome {
    /// a newer release: its tag
    Newer(String),
    UpToDate,
    Failed(String),
}

/// Start a check. `manual`: the user asked (always report); otherwise only a newer version is shown.
pub fn check(manual: bool) {
    let hwnd = app().hwnd as usize;
    std::thread::spawn(move || {
        let out = match fetch_latest_tag() {
            Ok(Some(tag)) if newer(&tag, VERSION) => Outcome::Newer(tag),
            Ok(_) => Outcome::UpToDate,
            Err(e) => Outcome::Failed(e),
        };
        let p = Box::into_raw(Box::new(out));
        unsafe {
            if PostMessageW(hwnd as HWND, WM_UPDATE, manual as WPARAM, p as LPARAM) == 0 {
                drop(Box::from_raw(p));
            }
        }
    });
}

/// "v1.2.10" > "1.2.9"
fn newer(tag: &str, cur: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim().trim_start_matches(['v', 'V']).split(['.', '-', '+']).map_while(|p| p.parse().ok()).collect()
    };
    let (a, b) = (parse(tag), parse(cur));
    if a.is_empty() {
        return false;
    }
    let n = a.len().max(b.len());
    let get = |v: &Vec<u64>, i: usize| v.get(i).copied().unwrap_or(0);
    for i in 0..n {
        if get(&a, i) != get(&b, i) {
            return get(&a, i) > get(&b, i);
        }
    }
    false
}

/// Ok(None): the repository has no release yet.
fn fetch_latest_tag() -> Result<Option<String>, String> {
    unsafe {
        let ses = WinHttpOpen(wz(&format!("AwayMPEG-Player/{VERSION}")).as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0);
        if ses.is_null() {
            return Err(format!("WinHttpOpen {}", GetLastError()));
        }
        WinHttpSetTimeouts(ses, 10000, 10000, 10000, 15000);
        let con = WinHttpConnect(ses, wz("api.github.com").as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0);
        let req = if con.is_null() {
            null_mut()
        } else {
            let path = format!("/repos/{REPO}/releases/latest");
            WinHttpOpenRequest(con, wz("GET").as_ptr(), wz(&path).as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE)
        };
        let close = || {
            if !req.is_null() {
                WinHttpCloseHandle(req);
            }
            if !con.is_null() {
                WinHttpCloseHandle(con);
            }
            WinHttpCloseHandle(ses);
        };
        if req.is_null() {
            let e = GetLastError();
            close();
            return Err(format!("WinHttpOpenRequest {e}"));
        }
        let hdr = wz("Accept: application/vnd.github+json\r\n");
        WinHttpAddRequestHeaders(req, hdr.as_ptr(), u32::MAX, WINHTTP_ADDREQ_FLAG_ADD);
        if WinHttpSendRequest(req, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(req, null_mut()) == 0 {
            let e = GetLastError();
            close();
            return Err(if crate::i18n::zh() { format!("無法連線到 GitHub（錯誤碼 {e}）。") } else { format!("Could not connect to GitHub (error {e}).") });
        }
        let mut status: u32 = 0;
        let mut len = 4u32;
        WinHttpQueryHeaders(req, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), &mut status as *mut u32 as _, &mut len, null_mut());
        let mut body = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let mut got = 0u32;
            if WinHttpReadData(req, buf.as_mut_ptr() as _, buf.len() as u32, &mut got) == 0 || got == 0 {
                break;
            }
            body.extend_from_slice(&buf[..got as usize]);
            if body.len() > 4 << 20 {
                break;
            }
        }
        close();
        match status {
            200 => {}
            404 => return Ok(None),
            s => return Err(format!("GitHub HTTP {s}")),
        }
        let text = String::from_utf8_lossy(&body);
        Ok(json_str(&text, "tag_name"))
    }
}

/// The string value of the first `"key": "..."` in a JSON text (enough for tag_name).
fn json_str(text: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let i = text.find(&pat)? + pat.len();
    let rest = text[i..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

pub fn open_url(url: &str) {
    unsafe {
        ShellExecuteW(null_mut(), wz("open").as_ptr(), wz(url).as_ptr(), null(), null(), SW_SHOWNORMAL);
    }
}

/// WM_UPDATE handler on the main window.
pub unsafe fn on_result(wp: WPARAM, lp: LPARAM) {
    let out = *Box::from_raw(lp as *mut Outcome);
    let manual = wp != 0;
    let a = app();
    let title = tr("Check for Updates", "檢查更新");
    match out {
        Outcome::Newer(tag) => {
            // an automatic check never interrupts fullscreen viewing or another dialog
            if !manual && (a.fullscreen || a.modal > 0) {
                return;
            }
            const GO: u32 = 10;
            let mut d = Dialog::new(title, 330, 120);
            d.pixmap(icons::APP, 2, 14, 14);
            let msg = format!(
                "{}\n{} {}\n{} {}",
                tr("A new version of AwayMPEG Player is available.", "AwayMPEG Player 有新版本可以下載。"),
                tr("Latest version:", "最新版本："),
                tag,
                tr("Your version:", "目前版本："),
                VERSION
            );
            d.label(0, &msg, 64, 14, 256, 50);
            d.button(GO, tr("&Download...", "前往下載(&D)..."), 120, 86, 110, 23, true);
            d.button(ID_CANCEL, tr("Later", "稍後"), 236, 86, 84, 23, false);
            d.on(|d, e| {
                if let Ev::Click(id) = e {
                    d.close(id);
                }
            });
            a.modal += 1;
            let r = dialog::run_modal(a.hwnd, d);
            app().modal -= 1;
            if r.result == GO {
                open_url(&format!("{REPO_URL}/releases/tag/{tag}"));
            }
        }
        Outcome::UpToDate if manual => {
            a.modal += 1;
            dialog::msgbox(a.hwnd, title, &format!("{}\n{} {}", tr("You are using the latest version.", "目前已是最新版本。"), tr("Version", "版本"), VERSION));
            app().modal -= 1;
        }
        Outcome::Failed(e) if manual => {
            a.modal += 1;
            dialog::msgbox(a.hwnd, title, &format!("{}\n{}", tr("Could not check for updates.", "無法檢查更新。"), e));
            app().modal -= 1;
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(newer("v1.0.1", "1.0.0"));
        assert!(newer("1.2.10", "1.2.9"));
        assert!(newer("v2.0", "1.9.9"));
        assert!(!newer("v1.0.0", "1.0.0"));
        assert!(!newer("1.0", "1.0.0"));
        assert!(!newer("v0.9.9", "1.0.0"));
        assert!(!newer("nightly", "1.0.0"));
    }

    #[test]
    fn tag_from_json() {
        let j = r#"{"url":"x","html_url":"https://github.com/a/b/releases/tag/v1.1.0","tag_name": "v1.1.0","name":"x"}"#;
        assert_eq!(json_str(j, "tag_name").as_deref(), Some("v1.1.0"));
        assert_eq!(json_str("{}", "tag_name"), None);
    }
}
