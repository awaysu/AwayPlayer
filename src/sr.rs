//! Super resolution: the GPU upscales the video to the screen size.
//! NVIDIA (RTX Video Super Resolution) and Intel (Video Super Resolution) run through the
//! D3D11 video processor (`d3d11vpp` filter with hardware decoding); other GPUs get mpv's
//! sharpest built-in scaler instead.

use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Graphics::Gdi::*;

use crate::app::app;
use crate::i18n::tr;
use crate::util::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Vendor {
    Nvidia,
    Intel,
    Other,
}

struct State {
    /// the `@sr` video filter currently added
    vf: Option<String>,
    /// hwdec is forced to d3d11va for the video processor
    hw_forced: bool,
    /// mpv's own scale / cscale, saved while the built-in scaler fallback is on
    scalers: Option<(String, String)>,
}

static STATE: Mutex<State> = Mutex::new(State { vf: None, hw_forced: false, scalers: None });

/// The primary display adapter's vendor.
pub fn vendor() -> Vendor {
    static V: OnceLock<Vendor> = OnceLock::new();
    *V.get_or_init(|| unsafe {
        let mut found = Vendor::Other;
        let mut i = 0;
        loop {
            let mut dd: DISPLAY_DEVICEW = std::mem::zeroed();
            dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            if EnumDisplayDevicesW(std::ptr::null(), i, &mut dd, 0) == 0 {
                break;
            }
            let name = from_wide(&dd.DeviceString).to_ascii_lowercase();
            let v = if name.contains("nvidia") {
                Vendor::Nvidia
            } else if name.contains("intel") {
                Vendor::Intel
            } else {
                Vendor::Other
            };
            if dd.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0 {
                found = v;
                break;
            }
            if found == Vendor::Other {
                found = v;
            }
            i += 1;
        }
        found
    })
}

pub fn tip() -> &'static str {
    match vendor() {
        Vendor::Nvidia => tr("Super Resolution (NVIDIA RTX Video)", "超解析度 (NVIDIA RTX Video)"),
        Vendor::Intel => tr("Super Resolution (Intel VSR)", "超解析度 (Intel VSR)"),
        Vendor::Other => tr("Super Resolution (high-quality scaler)", "超解析度 (高品質縮放)"),
    }
}

/// hwdec value to use: d3d11va while the video processor needs it, else the user's setting.
pub fn hwdec_value() -> &'static str {
    if STATE.lock().map(|s| s.hw_forced).unwrap_or(false) {
        "d3d11va"
    } else if app().cfg.hwdec {
        "auto-safe"
    } else {
        "no"
    }
}

/// Upscale factor from the video height to the height of the monitor showing the player.
unsafe fn factor(vh: i64) -> f64 {
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    let hm = MonitorFromWindow(app().hwnd, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(hm, &mut mi);
    let f = rh(&mi.rcMonitor) as f64 / vh.max(1) as f64;
    (f.clamp(1.0, 4.0) * 20.0).round() / 20.0
}

/// Bring mpv in line with the setting (call after a toggle and when the video size changes).
pub unsafe fn apply() {
    let a = app();
    let Some(m) = app().m() else { return };
    let Ok(mut st) = STATE.lock() else { return };
    let on = a.cfg.super_res;
    let v = vendor();
    let hw = on && v != Vendor::Other;

    // hardware path: hardware decoding into the D3D11 video processor
    if hw != st.hw_forced {
        st.hw_forced = hw;
        m.set_str("hwdec", if hw { "d3d11va" } else if a.cfg.hwdec { "auto-safe" } else { "no" });
    }
    let want = if hw && a.vh > 0 {
        let f = factor(a.vh);
        // nothing to upscale when the video is already as tall as the screen
        (f > 1.0).then(|| format!("@sr:d3d11vpp=scale={f:.2}:scaling-mode={}", if v == Vendor::Nvidia { "nvidia" } else { "intel" }))
    } else {
        None
    };
    if want != st.vf {
        if st.vf.is_some() {
            m.command(&["vf", "remove", "@sr"]);
        }
        if let Some(f) = &want {
            m.command(&["vf", "add", f]);
        }
        st.vf = want;
    }

    // fallback: mpv's sharpest built-in upscaler
    let soft = on && v == Vendor::Other;
    if soft && st.scalers.is_none() {
        let s = m.get_str("scale").unwrap_or_else(|| "lanczos".into());
        let c = m.get_str("cscale").unwrap_or_else(|| "lanczos".into());
        st.scalers = Some((s, c));
        m.set_str("scale", "ewa_lanczossharp");
        m.set_str("cscale", "ewa_lanczossharp");
    } else if !soft {
        if let Some((s, c)) = st.scalers.take() {
            m.set_str("scale", &s);
            m.set_str("cscale", &c);
        }
    }
}

/// The super resolution button.
pub unsafe fn toggle() {
    let a = app();
    a.cfg.super_res = !a.cfg.super_res;
    apply();
    a.lcd(if a.cfg.super_res { "SUPER RES ON" } else { "SUPER RES OFF" });
}
