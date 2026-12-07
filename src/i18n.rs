use std::sync::atomic::{AtomicBool, Ordering};

static ZH: AtomicBool = AtomicBool::new(true);

pub fn set_zh(b: bool) {
    ZH.store(b, Ordering::Relaxed)
}
pub fn zh() -> bool {
    ZH.load(Ordering::Relaxed)
}
/// Pick the English or Traditional Chinese string for the current UI language.
pub fn tr<'a>(en: &'a str, zh_tw: &'a str) -> &'a str {
    if zh() { zh_tw } else { en }
}
