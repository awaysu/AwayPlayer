//! Minimal dynamic binding to libmpv-2.dll (loaded at runtime, no import lib needed).
#![allow(dead_code)]
use std::ffi::{c_char, c_void, CStr, CString};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

use crate::util::wz;

pub const FMT_NONE: i32 = 0;
pub const FMT_STRING: i32 = 1;
pub const FMT_FLAG: i32 = 3;
pub const FMT_INT64: i32 = 4;
pub const FMT_DOUBLE: i32 = 5;

pub const EV_NONE: i32 = 0;
pub const EV_SHUTDOWN: i32 = 1;
pub const EV_START_FILE: i32 = 6;
pub const EV_END_FILE: i32 = 7;
pub const EV_FILE_LOADED: i32 = 8;
pub const EV_CLIENT_MESSAGE: i32 = 16;
pub const EV_VIDEO_RECONFIG: i32 = 17;
pub const EV_PROPERTY_CHANGE: i32 = 22;

pub const END_REASON_ERROR: i32 = 4;

#[repr(C)]
pub struct Event {
    pub event_id: i32,
    pub error: i32,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}
#[repr(C)]
pub struct EventProperty {
    pub name: *const c_char,
    pub format: i32,
    pub data: *mut c_void,
}
#[repr(C)]
pub struct EventEndFile {
    pub reason: i32,
    pub error: i32,
    pub playlist_entry_id: i64,
    pub playlist_insert_id: i64,
    pub playlist_insert_num_entries: i32,
}
#[repr(C)]
pub struct EventClientMessage {
    pub num_args: i32,
    pub args: *const *const c_char,
}

type H = *mut c_void;

struct Api {
    create: unsafe extern "C" fn() -> H,
    initialize: unsafe extern "C" fn(H) -> i32,
    set_option_string: unsafe extern "C" fn(H, *const c_char, *const c_char) -> i32,
    command: unsafe extern "C" fn(H, *const *const c_char) -> i32,
    command_async: unsafe extern "C" fn(H, u64, *const *const c_char) -> i32,
    set_property_string: unsafe extern "C" fn(H, *const c_char, *const c_char) -> i32,
    set_property: unsafe extern "C" fn(H, *const c_char, i32, *mut c_void) -> i32,
    get_property: unsafe extern "C" fn(H, *const c_char, i32, *mut c_void) -> i32,
    get_property_string: unsafe extern "C" fn(H, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    observe_property: unsafe extern "C" fn(H, u64, *const c_char, i32) -> i32,
    wait_event: unsafe extern "C" fn(H, f64) -> *mut Event,
    set_wakeup_callback: unsafe extern "C" fn(H, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void),
    terminate_destroy: unsafe extern "C" fn(H),
}

pub struct Mpv {
    api: Api,
    h: H,
}

/// Owned copy of the interesting parts of an mpv event.
pub enum Ev {
    Prop { id: u64, val: PVal },
    StartFile,
    FileLoaded,
    EndFile { reason: i32, error: i32 },
    ClientMessage(Vec<String>),
    VideoReconfig,
    Shutdown,
    Other,
}
pub enum PVal {
    None,
    Flag(bool),
    Int(i64),
    Double(f64),
    Str(String),
}

fn cs(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap()
}

impl Mpv {
    pub fn load() -> Result<Mpv, String> {
        unsafe {
            let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
            let mut lib = std::ptr::null_mut();
            if let Some(d) = dir {
                let p = d.join("libmpv-2.dll");
                lib = LoadLibraryW(wz(&p.to_string_lossy()).as_ptr());
            }
            if lib.is_null() {
                lib = LoadLibraryW(wz("libmpv-2.dll").as_ptr());
            }
            if lib.is_null() {
                return Err("libmpv-2.dll".into());
            }
            macro_rules! sym {
                ($name:literal) => {{
                    match GetProcAddress(lib, concat!($name, "\0").as_ptr()) {
                        Some(f) => std::mem::transmute(f),
                        None => return Err(format!("libmpv: missing {}", $name)),
                    }
                }};
            }
            let api = Api {
                create: sym!("mpv_create"),
                initialize: sym!("mpv_initialize"),
                set_option_string: sym!("mpv_set_option_string"),
                command: sym!("mpv_command"),
                command_async: sym!("mpv_command_async"),
                set_property_string: sym!("mpv_set_property_string"),
                set_property: sym!("mpv_set_property"),
                get_property: sym!("mpv_get_property"),
                get_property_string: sym!("mpv_get_property_string"),
                free: sym!("mpv_free"),
                observe_property: sym!("mpv_observe_property"),
                wait_event: sym!("mpv_wait_event"),
                set_wakeup_callback: sym!("mpv_set_wakeup_callback"),
                terminate_destroy: sym!("mpv_terminate_destroy"),
            };
            let h = (api.create)();
            if h.is_null() {
                return Err("mpv_create failed".into());
            }
            Ok(Mpv { api, h })
        }
    }

    pub fn set_option(&self, k: &str, v: &str) -> i32 {
        unsafe { (self.api.set_option_string)(self.h, cs(k).as_ptr(), cs(v).as_ptr()) }
    }
    pub fn initialize(&self) -> bool {
        unsafe { (self.api.initialize)(self.h) >= 0 }
    }

    fn with_args<R>(args: &[&str], f: impl FnOnce(*const *const c_char) -> R) -> R {
        let owned: Vec<CString> = args.iter().map(|a| cs(a)).collect();
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        f(ptrs.as_ptr())
    }
    /// Synchronous command.
    pub fn command(&self, args: &[&str]) -> i32 {
        Self::with_args(args, |p| unsafe { (self.api.command)(self.h, p) })
    }
    /// Fire-and-forget command (does not block the UI thread).
    pub fn cmd(&self, args: &[&str]) {
        Self::with_args(args, |p| unsafe { (self.api.command_async)(self.h, 0, p) });
    }

    pub fn set_str(&self, k: &str, v: &str) -> i32 {
        unsafe { (self.api.set_property_string)(self.h, cs(k).as_ptr(), cs(v).as_ptr()) }
    }
    pub fn set_flag(&self, k: &str, v: bool) -> i32 {
        let mut i: i32 = v as i32;
        unsafe { (self.api.set_property)(self.h, cs(k).as_ptr(), FMT_FLAG, &mut i as *mut i32 as *mut c_void) }
    }
    pub fn set_f64(&self, k: &str, v: f64) -> i32 {
        let mut d = v;
        unsafe { (self.api.set_property)(self.h, cs(k).as_ptr(), FMT_DOUBLE, &mut d as *mut f64 as *mut c_void) }
    }
    pub fn get_str(&self, k: &str) -> Option<String> {
        unsafe {
            let p = (self.api.get_property_string)(self.h, cs(k).as_ptr());
            if p.is_null() {
                return None;
            }
            let s = CStr::from_ptr(p).to_string_lossy().into_owned();
            (self.api.free)(p as *mut c_void);
            Some(s)
        }
    }
    pub fn get_f64(&self, k: &str) -> Option<f64> {
        let mut d: f64 = 0.0;
        let r = unsafe { (self.api.get_property)(self.h, cs(k).as_ptr(), FMT_DOUBLE, &mut d as *mut f64 as *mut c_void) };
        if r >= 0 { Some(d) } else { None }
    }
    pub fn get_i64(&self, k: &str) -> Option<i64> {
        let mut d: i64 = 0;
        let r = unsafe { (self.api.get_property)(self.h, cs(k).as_ptr(), FMT_INT64, &mut d as *mut i64 as *mut c_void) };
        if r >= 0 { Some(d) } else { None }
    }
    pub fn get_flag(&self, k: &str) -> Option<bool> {
        let mut d: i32 = 0;
        let r = unsafe { (self.api.get_property)(self.h, cs(k).as_ptr(), FMT_FLAG, &mut d as *mut i32 as *mut c_void) };
        if r >= 0 { Some(d != 0) } else { None }
    }
    pub fn observe(&self, id: u64, name: &str, fmt: i32) {
        unsafe {
            (self.api.observe_property)(self.h, id, cs(name).as_ptr(), fmt);
        }
    }
    pub fn set_wakeup(&self, cb: unsafe extern "C" fn(*mut c_void), data: *mut c_void) {
        unsafe { (self.api.set_wakeup_callback)(self.h, Some(cb), data) }
    }

    /// Non-blocking poll; returns None when the queue is empty.
    pub fn poll(&self) -> Option<Ev> {
        unsafe {
            let e = &*(self.api.wait_event)(self.h, 0.0);
            Some(match e.event_id {
                EV_NONE => return None,
                EV_SHUTDOWN => Ev::Shutdown,
                EV_START_FILE => Ev::StartFile,
                EV_FILE_LOADED => Ev::FileLoaded,
                EV_VIDEO_RECONFIG => Ev::VideoReconfig,
                EV_END_FILE => {
                    let d = &*(e.data as *const EventEndFile);
                    Ev::EndFile { reason: d.reason, error: d.error }
                }
                EV_CLIENT_MESSAGE => {
                    let d = &*(e.data as *const EventClientMessage);
                    let mut v = Vec::new();
                    for i in 0..d.num_args as usize {
                        let a = *d.args.add(i);
                        if !a.is_null() {
                            v.push(CStr::from_ptr(a).to_string_lossy().into_owned());
                        }
                    }
                    Ev::ClientMessage(v)
                }
                EV_PROPERTY_CHANGE => {
                    let p = &*(e.data as *const EventProperty);
                    let val = if p.data.is_null() {
                        PVal::None
                    } else {
                        match p.format {
                            FMT_FLAG => PVal::Flag(*(p.data as *const i32) != 0),
                            FMT_INT64 => PVal::Int(*(p.data as *const i64)),
                            FMT_DOUBLE => PVal::Double(*(p.data as *const f64)),
                            FMT_STRING => {
                                let s = *(p.data as *const *const c_char);
                                if s.is_null() { PVal::None } else { PVal::Str(CStr::from_ptr(s).to_string_lossy().into_owned()) }
                            }
                            _ => PVal::None,
                        }
                    };
                    Ev::Prop { id: e.reply_userdata, val }
                }
                _ => Ev::Other,
            })
        }
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        unsafe { (self.api.terminate_destroy)(self.h) }
    }
}
