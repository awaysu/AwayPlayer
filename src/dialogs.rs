//! Concrete dialogs: file/folder/URL open, preferences, video settings, media info, about.
use std::ptr::{null, null_mut};

use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Shell::*;

use crate::app::app;
use crate::dialog::{self, Dialog, Ev, ID_CANCEL, ID_OK};
use crate::i18n::tr;
use crate::icons;
use crate::skin::Skin;
use crate::util::*;

fn filter_string() -> Vec<u16> {
    let vids: Vec<String> = VIDEO_EXTS.iter().map(|e| format!("*.{e}")).collect();
    let auds: Vec<String> = AUDIO_EXTS.iter().map(|e| format!("*.{e}")).collect();
    let all = format!("{};{}", vids.join(";"), auds.join(";"));
    let s = format!(
        "{}\0{}\0{}\0{}\0{}\0{}\0{}\0*.*\0\0",
        tr("All Media Files", "所有媒體檔案"),
        all,
        tr("Video Files", "影片檔案"),
        vids.join(";"),
        tr("Audio Files", "音樂檔案"),
        auds.join(";"),
        tr("All Files (*.*)", "所有檔案 (*.*)")
    );
    s.encode_utf16().collect()
}

unsafe fn get_open(title: &str, filter: &[u16], multi: bool) -> Vec<String> {
    let a = app();
    let mut buf = vec![0u16; 65536];
    let init = wz(&a.cfg.last_folder);
    let title_w = wz(title);
    let mut ofn: OPENFILENAMEW = std::mem::zeroed();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = a.hwnd;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrTitle = title_w.as_ptr();
    if !a.cfg.last_folder.is_empty() {
        ofn.lpstrInitialDir = init.as_ptr();
    }
    ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_ENABLESIZING | if multi { OFN_ALLOWMULTISELECT } else { 0 };
    a.modal += 1;
    let ok = GetOpenFileNameW(&mut ofn) != 0;
    a.modal -= 1;
    if !ok {
        return vec![];
    }
    // parse "dir\0file1\0file2\0\0" or "fullpath\0\0"
    let mut parts = Vec::new();
    let mut start = 0;
    for i in 0..buf.len() {
        if buf[i] == 0 {
            if i == start {
                break;
            }
            parts.push(String::from_utf16_lossy(&buf[start..i]));
            start = i + 1;
        }
    }
    if parts.len() <= 1 {
        return parts;
    }
    let dir = parts[0].trim_end_matches('\\').to_string();
    parts[1..].iter().map(|f| format!("{dir}\\{f}")).collect()
}

pub fn open_file() {
    unsafe {
        let f = filter_string();
        let files = get_open(tr("Open File", "開啟檔案"), &f, true);
        if !files.is_empty() {
            app().open_paths(files);
        }
    }
}

pub fn open_folder() {
    unsafe {
        let a = app();
        let title = wz(tr("Select a folder of videos or music:", "請選擇影片或音樂所在的資料夾："));
        let mut name = vec![0u16; 260];
        let bi = BROWSEINFOW {
            hwndOwner: a.hwnd,
            pidlRoot: null_mut(),
            pszDisplayName: name.as_mut_ptr(),
            lpszTitle: title.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS,
            lpfn: None,
            lParam: 0,
            iImage: 0,
        };
        a.modal += 1;
        let pidl = SHBrowseForFolderW(&bi);
        a.modal -= 1;
        if pidl.is_null() {
            return;
        }
        let mut path = vec![0u16; 1024];
        let ok = SHGetPathFromIDListW(pidl, path.as_mut_ptr()) != 0;
        CoTaskMemFree(pidl as *const _);
        if ok {
            app().open_folder(&from_wide(&path));
        }
    }
}

pub fn load_subtitle() {
    unsafe {
        let s = format!("{}\0*.srt;*.ass;*.ssa;*.sub;*.idx;*.vtt;*.sup\0{}\0*.*\0\0", tr("Subtitle Files", "字幕檔案"), tr("All Files (*.*)", "所有檔案 (*.*)"));
        let f: Vec<u16> = s.encode_utf16().collect();
        let files = get_open(tr("Load Subtitle", "載入字幕"), &f, false);
        if let Some(p) = files.first() {
            if let Some(m) = app().m() {
                m.cmd(&["sub-add", p, "select"]);
            }
            app().lcd("SUBTITLE LOADED");
        }
    }
}

pub unsafe fn modal(d: Box<Dialog>) -> Box<Dialog> {
    let a = app();
    a.modal += 1;
    let r = dialog::run_modal(a.hwnd, d);
    app().modal -= 1;
    r
}

pub fn open_url() {
    unsafe {
        let mut d = Dialog::new(tr("Open URL", "開啟網址"), 360, 104);
        d.label(0, tr("Enter the address (URL) of a network stream or file:", "請輸入網路串流或檔案的網址 (URL)："), 10, 10, 340, 16);
        d.edit(10, "", 10, 30, 340, 22, false, false);
        d.button(ID_OK, tr("OK", "確定"), 194, 66, 75, 23, true);
        d.button(ID_CANCEL, tr("Cancel", "取消"), 275, 66, 75, 23, false);
        let d = modal(d);
        if d.result == ID_OK {
            let url = d.text_of(10).trim().to_string();
            if !url.is_empty() {
                app().open_paths(vec![url]);
            }
        }
    }
}

pub fn about() {
    unsafe {
        const GITHUB: u32 = 10;
        const UPDATE: u32 = 11;
        let mut d = Dialog::new(tr("About AwayMPEG Player", "關於 AwayMPEG Player"), 360, 252);
        d.pixmap(icons::APP, 2, 14, 14);
        d.label(0, "AwayMPEG Player", 64, 14, 280, 16);
        d.label(0, &format!("{} {}", tr("Version", "版本"), crate::update::VERSION), 64, 32, 280, 16);
        d.label(0, tr("Author: Awaysu", "作者：Awaysu"), 64, 50, 280, 16);
        d.label(0, tr("Copyright © 2026 Awaysu. License: MIT", "Copyright © 2026 Awaysu　授權：MIT"), 64, 68, 290, 16);
        d.label(0, crate::update::REPO_URL, 64, 86, 280, 16);
        d.label(0, tr("Retro MPEG / VCD style media player.", "復古 MPEG / VCD 風格媒體播放器。"), 64, 110, 280, 16);
        d.label(0, tr("Playback engine: libmpv (FFmpeg)", "播放核心：libmpv (FFmpeg)"), 64, 128, 280, 16);
        d.label(
            0,
            tr("libmpv is licensed under the GNU GPL; icons: Google Material Icons (Apache 2.0). See THIRD-PARTY.md.", "libmpv 以 GNU GPL 授權；圖示為 Google Material Icons（Apache 2.0）。詳見 THIRD-PARTY.md。"),
            64,
            146,
            286,
            34,
        );
        d.group("", 10, 188, 340, 4);
        d.button(GITHUB, "&GitHub...", 10, 202, 84, 23, false);
        d.button(UPDATE, tr("Check for &Updates...", "檢查更新(&U)..."), 100, 202, 120, 23, false);
        d.button(ID_OK, tr("OK", "確定"), 275, 202, 75, 23, true);
        d.on(|d, e| match e {
            Ev::Click(GITHUB) => crate::update::open_url(crate::update::REPO_URL),
            Ev::Click(UPDATE) => crate::update::check(true),
            Ev::Click(id) => d.close(id),
            _ => {}
        });
        modal(d);
    }
}

pub fn media_info() {
    unsafe {
        let a = app();
        let Some(m) = a.m() else { return };
        if !a.loaded {
            return;
        }
        let g = |p: &str| m.get_str(p).unwrap_or_else(|| "-".into());
        let path = a.cur.and_then(|i| a.playlist.get(i)).cloned().unwrap_or_default();
        let size = m.get_i64("file-size").map(|s| format!("{:.2} MB ({} bytes)", s as f64 / 1048576.0, s)).unwrap_or_else(|| "-".into());
        let vbr = m.get_f64("video-bitrate").map(|b| format!("{:.0} kbps", b / 1000.0)).unwrap_or_else(|| "-".into());
        let abr = m.get_f64("audio-bitrate").map(|b| format!("{:.0} kbps", b / 1000.0)).unwrap_or_else(|| "-".into());
        let lines = [
            format!("{}: {}", tr("File", "檔案"), file_name(&path)),
            format!("{}: {}", tr("Location", "位置"), path),
            format!("{}: {}", tr("Size", "大小"), size),
            format!("{}: {}", tr("Container", "容器格式"), g("file-format")),
            format!("{}: {}", tr("Duration", "長度"), fmt_time(a.dur)),
            String::new(),
            format!("[{}]", tr("Video", "影像")),
            format!("{}: {}", tr("Codec", "編碼"), g("video-codec")),
            format!("{}: {} x {}", tr("Resolution", "解析度"), a.vw, a.vh),
            format!("{}: {:.3}", "FPS", a.fps),
            format!("{}: {}", tr("Bitrate", "位元率"), vbr),
            format!("{}: {}", tr("Pixel format", "像素格式"), g("video-params/pixelformat")),
            format!("{}: {}", tr("Hardware decoder", "硬體解碼"), g("hwdec-current")),
            String::new(),
            format!("[{}]", tr("Audio", "音訊")),
            format!("{}: {}", tr("Codec", "編碼"), g("audio-codec")),
            format!("{}: {} Hz", tr("Sample rate", "取樣率"), g("audio-params/samplerate")),
            format!("{}: {}", tr("Channels", "聲道"), g("audio-params/channel-count")),
            format!("{}: {}", tr("Bitrate", "位元率"), abr),
        ];
        let text = lines.join("\r\n");
        let mut d = Dialog::new(tr("Media Information", "媒體資訊"), 420, 300);
        d.edit(10, &text, 10, 10, 400, 246, true, true);
        d.button(ID_OK, tr("OK", "確定"), 335, 266, 75, 23, true);
        modal(d);
    }
}

const EQ: [(&str, &str, &str); 5] = [
    ("brightness", "Brightness", "亮度"),
    ("contrast", "Contrast", "對比"),
    ("saturation", "Saturation", "飽和度"),
    ("gamma", "Gamma", "伽瑪"),
    ("hue", "Hue", "色調"),
];

pub fn video_settings() {
    unsafe {
        let a = app();
        let mut d = Dialog::new(tr("Video Settings", "影像設定"), 330, 214);
        d.group(tr("Picture", "畫面"), 8, 4, 314, 166);
        for (i, (_, en, zh)) in EQ.iter().enumerate() {
            let y = 24 + i as i32 * 28;
            d.label_fmt(0, tr(en, zh), 18, y + 3, 76, 16, 0x24 /* DT_SINGLELINE|DT_VCENTER */);
            d.slider(701 + i as u32, 96, y, 170, -100, 100, a.eq[i]);
            d.label_fmt(711 + i as u32, &format!("{:+}", a.eq[i]), 270, y + 3, 44, 16, 0x26 /* right */);
        }
        d.button(720, tr("&Reset", "重設(&R)"), 8, 180, 75, 23, false);
        d.button(ID_OK, tr("Close", "關閉"), 247, 180, 75, 23, true);
        d.on(|d, e| match e {
            Ev::Change(id) if (701..706).contains(&id) => {
                let i = (id - 701) as usize;
                let v = d.slider_val(id);
                app().eq[i] = v;
                if let Some(m) = app().m() {
                    m.set_str(EQ[i].0, &v.to_string());
                }
                d.set_text(711 + i as u32, &format!("{:+}", v));
            }
            Ev::Click(720) => {
                for i in 0..5 {
                    app().eq[i] = 0;
                    d.set_slider(701 + i as u32, 0);
                    d.set_text(711 + i as u32, "+0");
                    if let Some(m) = app().m() {
                        m.set_str(EQ[i].0, "0");
                    }
                }
            }
            Ev::Click(ID_OK) | Ev::Click(ID_CANCEL) => d.close(ID_OK),
            _ => {}
        });
        modal(d);
    }
}

// ---------------------------------------------------------------- preferences

const ASSOC_EXTS: [&str; 24] = [
    "mp4", "mkv", "avi", "mpg", "mpeg", "dat", "vob", "wmv", "mov", "flv", "webm", "ts", "m2ts", "3gp", "mp3", "flac", "wav", "wma", "aac", "m4a", "mpa", "mp2", "ogg", "opus",
];

unsafe fn reg_set(root: HKEY, path: &str, name: Option<&str>, val: &str) -> bool {
    let mut hk: HKEY = null_mut();
    let p = wz(path);
    if RegCreateKeyExW(root, p.as_ptr(), 0, null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, null(), &mut hk, null_mut()) != 0 {
        return false;
    }
    let v = wz(val);
    let n = name.map(wz);
    let r = RegSetValueExW(hk, n.as_ref().map(|n| n.as_ptr()).unwrap_or(null()), 0, REG_SZ, v.as_ptr() as *const u8, (v.len() * 2) as u32);
    RegCloseKey(hk);
    r == 0
}

unsafe fn register_assoc(exts: &[&str]) -> bool {
    let exe = exe_path();
    let cmd = format!("\"{exe}\" \"%1\"");
    let prog = "AwayMPEG.Media";
    let mut ok = reg_set(HKEY_CURRENT_USER, &format!("Software\\Classes\\{prog}"), None, "AwayMPEG Media File");
    ok &= reg_set(HKEY_CURRENT_USER, &format!("Software\\Classes\\{prog}\\DefaultIcon"), None, &format!("{exe},0"));
    ok &= reg_set(HKEY_CURRENT_USER, &format!("Software\\Classes\\{prog}\\shell\\open\\command"), None, &cmd);
    ok &= reg_set(HKEY_CURRENT_USER, "Software\\Classes\\Applications\\AwayVideoPlayer.exe\\shell\\open\\command", None, &cmd);
    reg_set(HKEY_CURRENT_USER, "Software\\Classes\\Applications\\AwayVideoPlayer.exe", Some("FriendlyAppName"), "AwayMPEG Player");
    for e in exts {
        ok &= reg_set(HKEY_CURRENT_USER, &format!("Software\\Classes\\.{e}\\OpenWithProgids"), Some(prog), "");
        reg_set(HKEY_CURRENT_USER, &format!("Software\\Classes\\Applications\\AwayVideoPlayer.exe\\SupportedTypes"), Some(&format!(".{e}")), "");
    }
    SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null());
    ok
}

unsafe fn apply_prefs(d: &mut Dialog, assoc: bool) {
    let a = app();
    let c = &mut a.cfg;
    c.remember_window = d.checked(101);
    c.remember_folder = d.checked(102);
    c.show_recent = d.checked(103);
    c.single_instance = d.checked(104);
    c.check_update = d.checked(108);
    c.tray = d.checked(105);
    c.autoplay_next = d.checked(201);
    c.folder_playlist = d.checked(202);
    c.repeat = d.checked(203);
    c.resume = d.checked(204);
    c.precise_seek = d.checked(205);
    c.hwdec = d.checked(301);
    c.deinterlace = d.checked(302);
    c.remember_volume = d.checked(401);
    c.normalize = d.checked(402);
    c.sub_auto = d.checked(501);
    c.sub_size = d.slider_val(502);
    c.sub_lang = d.text_of(504).trim().to_string();
    let c = c.clone();
    if let Some(m) = a.m() {
        m.set_str("hwdec", crate::sr::hwdec_value());
        m.set_str("deinterlace", if c.deinterlace { "yes" } else { "no" });
        m.set_str("af", if c.normalize { "dynaudnorm" } else { "" });
        m.set_str("sub-auto", if c.sub_auto { "fuzzy" } else { "no" });
        m.set_str("sub-font-size", &c.sub_size.to_string());
        m.set_str("slang", &c.sub_lang);
        m.set_str("hr-seek", if c.precise_seek { "yes" } else { "default" });
        m.set_str("resume-playback", if c.resume { "yes" } else { "no" });
    }
    let zh = d.checked(106);
    if zh != crate::i18n::zh() {
        a.set_lang(zh);
    }
    let skin = if d.checked(110) { Skin::Blue } else { Skin::Classic };
    let reskin = skin != a.cfg.skin;
    if reskin {
        a.set_skin(skin);
    }
    if assoc {
        let exts: Vec<&str> = ASSOC_EXTS.iter().enumerate().filter(|(i, _)| d.checked(600 + *i as u32)).map(|(_, e)| *e).collect();
        if !exts.is_empty() {
            let ok = register_assoc(&exts);
            dialog::msgbox(
                d.hwnd,
                tr("File Association", "檔案關聯"),
                if ok {
                    tr(
                        "AwayMPEG Player was registered for the selected file types.\nWindows asks you to confirm the default program:\nright-click a file > Open with > Choose another app.",
                        "已為選取的檔案類型註冊 AwayMPEG Player。\nWindows 需要您確認預設程式：\n在檔案上按右鍵 > 開啟檔案 > 選擇其他應用程式。",
                    )
                } else {
                    tr("Could not write the file associations.", "無法寫入檔案關聯設定。")
                },
            );
        }
    }
    a.cfg.save();
    a.inv_all();
    if reskin {
        d.reskin(); // "Apply" keeps this dialog open
    }
}

pub fn preferences() {
    unsafe {
        let a = app();
        let c = a.cfg.clone();
        let mut d = Dialog::new(tr("Preferences", "偏好設定"), 420, 316);
        let tabs = [tr("General", "一般"), tr("Playback", "播放"), tr("Video", "視訊"), tr("Audio", "音訊"), tr("Subtitle", "字幕"), tr("Association", "檔案關聯")];
        d.tabs(1000, &tabs, 6, 6, 408, 266);
        let x = 20;
        let w = 380;

        d.page(Some(0));
        d.check(101, tr("Remember window size and position", "記住視窗大小與位置"), x, 38, w, c.remember_window);
        d.check(102, tr("Remember last opened folder", "記住上次開啟的資料夾"), x, 60, w, c.remember_folder);
        d.check(103, tr("Show recent files", "顯示最近開啟的檔案"), x, 82, w, c.show_recent);
        d.check(104, tr("Allow only one instance", "只允許執行一個程式"), x, 104, w, c.single_instance);
        d.check(105, tr("Minimize to system tray", "最小化至系統匣"), x, 126, w, c.tray);
        d.group("語言 / Language", x, 158, 184, 64);
        d.radio(106, 1, "中文 (繁體)", x + 14, 178, 160, c.lang_zh);
        d.radio(107, 1, "English", x + 14, 198, 160, !c.lang_zh);
        d.group(tr("Skin", "外觀"), x + 196, 158, 184, 64);
        d.radio(109, 2, tr("Classic Windows 95", "經典 Windows 95"), x + 210, 178, 160, c.skin == Skin::Classic);
        d.radio(110, 2, tr("Light Blue", "淺藍"), x + 210, 198, 160, c.skin == Skin::Blue);
        d.check(108, tr("Check for updates at startup", "啟動時自動檢查更新"), x, 232, w, c.check_update);

        d.page(Some(1));
        d.check(201, tr("Automatically play the next file", "自動播放下一個檔案"), x, 38, w, c.autoplay_next);
        d.check(202, tr("Add other files in the same folder to the playlist", "將同資料夾的其他檔案加入播放清單"), x, 60, w, c.folder_playlist);
        d.check(203, tr("Repeat playlist", "重複播放清單"), x, 82, w, c.repeat);
        d.check(204, tr("Resume playback from the last position", "從上次停止的位置繼續播放"), x, 104, w, c.resume);
        d.check(205, tr("Precise seeking (frame accurate)", "精確跳轉 (以畫格為單位)"), x, 126, w, c.precise_seek);

        d.page(Some(2));
        d.check(301, tr("Hardware decoding (recommended, faster)", "硬體解碼 (建議，較快)"), x, 38, w, c.hwdec);
        d.check(302, tr("Deinterlace (for VCD / DVD / TV recordings)", "去交錯 (適用 VCD / DVD / 電視錄影)"), x, 60, w, c.deinterlace);
        d.button(303, tr("Video &Settings...", "影像設定(&S)..."), x, 94, 130, 23, false);

        d.page(Some(3));
        d.check(401, tr("Remember volume", "記住音量"), x, 38, w, c.remember_volume);
        d.check(402, tr("Volume normalization", "音量正常化"), x, 60, w, c.normalize);
        d.label_fmt(0, tr("Volume:", "音量："), x, 96, 80, 16, 0x24);
        d.slider(403, x + 84, 93, 220, 0, 100, a.volume.round() as i32);
        d.label_fmt(404, &format!("{}%", a.volume.round() as i32), x + 310, 96, 50, 16, 0x24);

        d.page(Some(4));
        d.check(501, tr("Automatically load external subtitles", "自動載入外部字幕"), x, 38, w, c.sub_auto);
        d.label_fmt(0, tr("Font size:", "字型大小："), x, 72, 90, 16, 0x24);
        d.slider(502, x + 94, 69, 210, 20, 100, c.sub_size);
        d.label_fmt(503, &c.sub_size.to_string(), x + 310, 72, 50, 16, 0x24);
        d.label(0, tr("Preferred subtitle languages (comma separated):", "偏好的字幕語言 (以逗號分隔)："), x, 104, w, 16);
        d.edit(504, &c.sub_lang, x, 124, 300, 22, false, false);

        d.page(Some(5));
        d.label(0, tr("Register AwayMPEG Player for these file types:", "將 AwayMPEG Player 註冊給下列檔案類型："), x, 38, w, 16);
        for (i, e) in ASSOC_EXTS.iter().enumerate() {
            let col = (i % 4) as i32;
            let row = (i / 4) as i32;
            d.check(600 + i as u32, &format!(".{e}"), x + col * 92, 62 + row * 22, 88, false);
        }
        d.button(690, tr("Select &All", "全選(&A)"), x, 200, 90, 23, false);
        d.button(691, tr("Select &None", "全不選(&N)"), x + 96, 200, 90, 23, false);
        d.label(0, tr("Changes are applied with OK or Apply.", "按下「確定」或「套用」後生效。"), x, 232, w, 16);

        d.page(None);
        d.button(ID_OK, tr("OK", "確定"), 178, 284, 75, 23, true);
        d.button(ID_CANCEL, tr("Cancel", "取消"), 259, 284, 75, 23, false);
        d.button(3, tr("&Apply", "套用(&A)"), 340, 284, 75, 23, false);
        d.set_enabled(3, false);

        let mut assoc_dirty = false;
        d.on(move |d, e| match e {
            Ev::Change(403) => {
                let v = d.slider_val(403);
                d.set_text(404, &format!("{v}%"));
                app().set_volume(v as f64);
            }
            Ev::Change(502) => {
                let v = d.slider_val(502);
                d.set_text(503, &v.to_string());
                d.set_enabled(3, true);
            }
            Ev::Change(1000) => {}
            Ev::Change(id) => {
                if (600..620).contains(&id) {
                    assoc_dirty = true;
                }
                d.set_enabled(3, true);
            }
            Ev::Click(303) => video_settings(),
            Ev::Click(690) | Ev::Click(691) => {
                for i in 0..ASSOC_EXTS.len() {
                    d.set_checked(600 + i as u32, matches!(e, Ev::Click(690)));
                }
                assoc_dirty = true;
                d.set_enabled(3, true);
            }
            Ev::Click(3) => {
                apply_prefs(d, assoc_dirty);
                assoc_dirty = false;
                d.set_enabled(3, false);
            }
            Ev::Click(ID_OK) => {
                apply_prefs(d, assoc_dirty);
                d.close(ID_OK);
            }
            Ev::Click(ID_CANCEL) => d.close(ID_CANCEL),
            _ => {}
        });
        modal(d);
    }
}

/// The user's Pictures folder (default place for snapshots).
unsafe fn pictures_dir() -> String {
    let mut p: windows_sys::core::PWSTR = null_mut();
    let mut out = String::new();
    if SHGetKnownFolderPath(&FOLDERID_Pictures, 0, null_mut(), &mut p) == 0 && !p.is_null() {
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        out = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
    }
    if !p.is_null() {
        CoTaskMemFree(p as *const _);
    }
    out
}

/// Snapshot button: grab the current frame (playback pauses meanwhile) and ask where to save it.
pub fn snapshot() {
    unsafe {
        let a = app();
        if !crate::zoom::available() || a.m().is_none() {
            return;
        }
        // pause so the saved picture is the frame shown when the button was pressed
        let resume = !a.paused && !a.stopped && !a.eof;
        if let Some(m) = a.m() {
            m.set_flag("pause", true);
        }
        let src = a.cur.and_then(|i| a.playlist.get(i)).map(|p| file_name(p)).unwrap_or_else(|| a.media_title.clone());
        let stem = match src.rfind('.') {
            Some(i) if i > 0 => &src[..i],
            _ => src.as_str(),
        };
        let stem: String = stem.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
        let name = format!("{}_{}.png", if stem.is_empty() { "snapshot" } else { stem.as_str() }, fmt_time(a.time).replace(':', "-"));

        let mut buf = vec![0u16; 4096];
        let nw: Vec<u16> = name.encode_utf16().take(buf.len() - 1).collect();
        buf[..nw.len()].copy_from_slice(&nw);
        let filter: Vec<u16> = format!("{}\0*.png\0{}\0*.jpg;*.jpeg\0\0", tr("PNG Image (*.png)", "PNG 圖片 (*.png)"), tr("JPEG Image (*.jpg)", "JPEG 圖片 (*.jpg)")).encode_utf16().collect();
        let dir = if a.cfg.snap_folder.is_empty() { pictures_dir() } else { a.cfg.snap_folder.clone() };
        let dir_w = wz(&dir);
        let title_w = wz(tr("Save Snapshot", "儲存截圖"));
        let ext_w = wz("png");
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = a.hwnd;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title_w.as_ptr();
        ofn.lpstrDefExt = ext_w.as_ptr();
        if !dir.is_empty() {
            ofn.lpstrInitialDir = dir_w.as_ptr();
        }
        ofn.Flags = OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_ENABLESIZING | OFN_NOCHANGEDIR;
        a.modal += 1;
        let ok = GetSaveFileNameW(&mut ofn) != 0;
        a.modal -= 1;
        let a = app();
        if ok {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let mut path = String::from_utf16_lossy(&buf[..len]);
            // the image format follows the extension; add one that matches the chosen type
            if !matches!(ext_of(&path).as_str(), "png" | "jpg" | "jpeg") {
                path.push_str(if ofn.nFilterIndex == 2 { ".jpg" } else { ".png" });
            }
            let r = a.m().map(|m| m.command(&["screenshot-to-file", &path, "subtitles"])).unwrap_or(-1);
            if r < 0 {
                dialog::msgbox(a.hwnd, tr("Snapshot", "截圖"), &format!("{}\n{}", tr("Could not save the snapshot:", "無法儲存截圖："), path));
            } else {
                a.cfg.snap_folder = parent_dir(&path);
                a.lcd("SNAPSHOT SAVED");
            }
        }
        if resume {
            if let Some(m) = a.m() {
                m.set_flag("pause", false);
            }
        }
    }
}
