use std::path::PathBuf;

use crate::skin::Skin;
use crate::util::parent_dir;

#[derive(Clone)]
pub struct Settings {
    // General
    pub remember_window: bool,
    pub win: Option<(i32, i32, i32, i32)>,
    pub win_max: bool,
    pub remember_folder: bool,
    pub last_folder: String,
    pub show_recent: bool,
    pub recent: Vec<String>,
    pub single_instance: bool,
    pub check_update: bool,
    pub tray: bool,
    pub lang_zh: bool,
    pub skin: Skin,
    // Playback
    pub autoplay_next: bool,
    pub folder_playlist: bool,
    pub repeat: bool,
    pub resume: bool,
    pub precise_seek: bool,
    // Video
    pub hwdec: bool,
    pub deinterlace: bool,
    // Audio
    pub remember_volume: bool,
    pub volume: i32,
    pub normalize: bool,
    // Subtitle
    pub sub_auto: bool,
    pub sub_size: i32,
    pub sub_lang: String,
    // View
    pub show_panel: bool,
    pub show_status: bool,
    pub on_top: bool,
    /// playlist pin: in maximized / fullscreen the video shrinks to make room for the playlist
    pub playlist_pin: bool,
    /// folder the last snapshot was saved to
    pub snap_folder: String,
    /// edit mode: folder names of the six categories
    pub edit_names: [String; 6],
    /// edit mode: categories that accept new records
    pub edit_on: [bool; 6],
    /// edit mode: file to continue with, one per folder, most recent first
    pub edit_last: Vec<String>,
    /// folders of recently played files (edit mode drop-down)
    pub recent_dirs: Vec<String>,
    /// super resolution upscaling (this session only: never saved, starts off)
    pub super_res: bool,
}

fn default_zh() -> bool {
    // LANG_CHINESE primary language id = 0x04
    unsafe { (windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 0x3FF) == 0x04 }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            remember_window: true,
            win: None,
            win_max: false,
            remember_folder: true,
            last_folder: String::new(),
            show_recent: true,
            recent: Vec::new(),
            single_instance: false,
            check_update: true,
            tray: false,
            lang_zh: default_zh(),
            skin: Skin::Blue,
            autoplay_next: true,
            folder_playlist: true,
            repeat: false,
            resume: true,
            precise_seek: true,
            hwdec: true,
            deinterlace: false,
            remember_volume: true,
            volume: 80,
            normalize: false,
            sub_auto: true,
            sub_size: 46,
            sub_lang: "zh-TW,chi,zho,zh,eng,en".into(),
            show_panel: true,
            show_status: true,
            on_top: false,
            playlist_pin: false,
            snap_folder: String::new(),
            edit_names: std::array::from_fn(|i| (i + 1).to_string()),
            edit_on: [true; 6],
            edit_last: Vec::new(),
            recent_dirs: Vec::new(),
            super_res: false,
        }
    }
}

const RECENT_DIRS: usize = 15;

pub fn data_dir() -> PathBuf {
    let base = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    let d = base.join("AwayMPEG");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn b(v: &str) -> bool {
    v == "1" || v.eq_ignore_ascii_case("true")
}

impl Settings {
    pub fn path() -> PathBuf {
        data_dir().join("AwayMPEG.ini")
    }

    pub fn load() -> Settings {
        let mut s = Settings::default();
        let Ok(text) = std::fs::read_to_string(Self::path()) else { return s };
        let mut win = [None; 4];
        let mut recent: Vec<(usize, String)> = Vec::new();
        let mut recent_dirs: Vec<(usize, String)> = Vec::new();
        let mut edit_last: Vec<(usize, String)> = Vec::new();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "remember_window" => s.remember_window = b(v),
                "win_x" => win[0] = v.parse().ok(),
                "win_y" => win[1] = v.parse().ok(),
                "win_w" => win[2] = v.parse().ok(),
                "win_h" => win[3] = v.parse().ok(),
                "win_max" => s.win_max = b(v),
                "remember_folder" => s.remember_folder = b(v),
                "last_folder" => s.last_folder = v.to_string(),
                "show_recent" => s.show_recent = b(v),
                "single_instance" => s.single_instance = b(v),
                "check_update" => s.check_update = b(v),
                "tray" => s.tray = b(v),
                "lang" => s.lang_zh = v == "zh",
                "skin" => s.skin = Skin::from_key(v),
                "autoplay_next" => s.autoplay_next = b(v),
                "folder_playlist" => s.folder_playlist = b(v),
                "repeat" => s.repeat = b(v),
                "resume" => s.resume = b(v),
                "precise_seek" => s.precise_seek = b(v),
                "hwdec" => s.hwdec = b(v),
                "deinterlace" => s.deinterlace = b(v),
                "remember_volume" => s.remember_volume = b(v),
                "volume" => s.volume = v.parse().unwrap_or(80).clamp(0, 100),
                "normalize" => s.normalize = b(v),
                "sub_auto" => s.sub_auto = b(v),
                "sub_size" => s.sub_size = v.parse().unwrap_or(46).clamp(10, 120),
                "sub_lang" => s.sub_lang = v.to_string(),
                "show_panel" => s.show_panel = b(v),
                "show_status" => s.show_status = b(v),
                "on_top" => s.on_top = b(v),
                "playlist_pin" => s.playlist_pin = b(v),
                "snap_folder" => s.snap_folder = v.to_string(),
                _ => {
                    if let Some(n) = k.strip_prefix("edit_name") {
                        if let Ok(i) = n.parse::<usize>() {
                            if (1..=6).contains(&i) && !v.is_empty() {
                                s.edit_names[i - 1] = v.to_string();
                            }
                        }
                    } else if let Some(n) = k.strip_prefix("edit_on") {
                        if let Ok(i @ 1..=6) = n.parse::<usize>() {
                            s.edit_on[i - 1] = b(v);
                        }
                    } else if let Some(n) = k.strip_prefix("edit_last") {
                        if let Ok(i) = n.parse::<usize>() {
                            if !v.is_empty() {
                                edit_last.push((i, v.to_string()));
                            }
                        }
                    } else if let Some(n) = k.strip_prefix("recent_dir") {
                        if let Ok(i) = n.parse::<usize>() {
                            if !v.is_empty() {
                                recent_dirs.push((i, v.to_string()));
                            }
                        }
                    } else if let Some(n) = k.strip_prefix("recent") {
                        if let Ok(i) = n.parse::<usize>() {
                            if !v.is_empty() {
                                recent.push((i, v.to_string()));
                            }
                        }
                    }
                }
            }
        }
        if let [Some(x), Some(y), Some(w), Some(h)] = win {
            if w > 100 && h > 100 {
                s.win = Some((x, y, w, h));
            }
        }
        recent.sort_by_key(|r| r.0);
        s.recent = recent.into_iter().map(|r| r.1).take(10).collect();
        recent_dirs.sort_by_key(|r| r.0);
        s.recent_dirs = recent_dirs.into_iter().map(|r| r.1).take(RECENT_DIRS).collect();
        edit_last.sort_by_key(|r| r.0);
        s.edit_last = edit_last.into_iter().map(|r| r.1).take(RECENT_DIRS).collect();
        if !s.remember_volume {
            s.volume = 80;
        }
        s
    }

    pub fn save(&self) {
        let bl = |v: bool| if v { "1" } else { "0" };
        let mut o = String::from("; AwayMPEG Player settings\r\n");
        let mut kv = |k: &str, v: &str| {
            o.push_str(k);
            o.push('=');
            o.push_str(v);
            o.push_str("\r\n");
        };
        kv("remember_window", bl(self.remember_window));
        if let Some((x, y, w, h)) = self.win {
            kv("win_x", &x.to_string());
            kv("win_y", &y.to_string());
            kv("win_w", &w.to_string());
            kv("win_h", &h.to_string());
        }
        kv("win_max", bl(self.win_max));
        kv("remember_folder", bl(self.remember_folder));
        kv("last_folder", if self.remember_folder { &self.last_folder } else { "" });
        kv("show_recent", bl(self.show_recent));
        kv("single_instance", bl(self.single_instance));
        kv("check_update", bl(self.check_update));
        kv("tray", bl(self.tray));
        kv("lang", if self.lang_zh { "zh" } else { "en" });
        kv("skin", self.skin.key());
        kv("autoplay_next", bl(self.autoplay_next));
        kv("folder_playlist", bl(self.folder_playlist));
        kv("repeat", bl(self.repeat));
        kv("resume", bl(self.resume));
        kv("precise_seek", bl(self.precise_seek));
        kv("hwdec", bl(self.hwdec));
        kv("deinterlace", bl(self.deinterlace));
        kv("remember_volume", bl(self.remember_volume));
        kv("volume", &self.volume.to_string());
        kv("normalize", bl(self.normalize));
        kv("sub_auto", bl(self.sub_auto));
        kv("sub_size", &self.sub_size.to_string());
        kv("sub_lang", &self.sub_lang);
        kv("show_panel", bl(self.show_panel));
        kv("show_status", bl(self.show_status));
        kv("on_top", bl(self.on_top));
        kv("playlist_pin", bl(self.playlist_pin));
        kv("snap_folder", &self.snap_folder);
        for (i, r) in self.recent.iter().enumerate() {
            kv(&format!("recent{i}"), r);
        }
        for (i, n) in self.edit_names.iter().enumerate() {
            kv(&format!("edit_name{}", i + 1), n);
        }
        for (i, on) in self.edit_on.iter().enumerate() {
            kv(&format!("edit_on{}", i + 1), bl(*on));
        }
        for (i, r) in self.edit_last.iter().enumerate() {
            kv(&format!("edit_last{i}"), r);
        }
        for (i, r) in self.recent_dirs.iter().enumerate() {
            kv(&format!("recent_dir{i}"), r);
        }
        let _ = std::fs::write(Self::path(), o);
    }

    pub fn add_recent_dir(&mut self, d: &str) {
        if d.is_empty() {
            return;
        }
        self.recent_dirs.retain(|r| !r.eq_ignore_ascii_case(d));
        self.recent_dirs.insert(0, d.to_string());
        self.recent_dirs.truncate(RECENT_DIRS);
    }

    /// Remember where edit mode is in the folder of `p`.
    pub fn set_edit_last(&mut self, p: &str) {
        let dir = parent_dir(p);
        self.edit_last.retain(|r| !parent_dir(r).eq_ignore_ascii_case(&dir));
        self.edit_last.insert(0, p.to_string());
        self.edit_last.truncate(RECENT_DIRS);
    }

    /// The file edit mode was at in a folder.
    pub fn edit_last_in(&self, dir: &str) -> Option<&String> {
        self.edit_last.iter().find(|r| parent_dir(r).eq_ignore_ascii_case(dir))
    }

    pub fn add_recent(&mut self, p: &str) {
        self.recent.retain(|r| !r.eq_ignore_ascii_case(p));
        self.recent.insert(0, p.to_string());
        self.recent.truncate(10);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_last_keeps_one_file_per_folder() {
        let mut s = Settings::default();
        s.set_edit_last("C:\\a\\1.mp4");
        s.set_edit_last("C:\\b\\1.mp4");
        s.set_edit_last("c:\\A\\2.mp4");
        assert_eq!(s.edit_last, ["c:\\A\\2.mp4", "C:\\b\\1.mp4"]);
        assert_eq!(s.edit_last_in("C:\\a").unwrap(), "c:\\A\\2.mp4");
        assert!(s.edit_last_in("C:\\c").is_none());
    }
}
