use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=lib/libmpv-2.dll");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/app.ico");
    // program icon (resource 1) and version information
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/app.ico")
        .set("ProductName", "AwayMPEG Player")
        .set("FileDescription", "AwayMPEG Player")
        .set("CompanyName", "Awaysu")
        .set("LegalCopyright", "Copyright (c) 2026 Awaysu");
    res.compile().expect("cannot embed assets/app.ico");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    // OUT_DIR = target/<profile>/build/<pkg>-<hash>/out
    let Some(profile_dir) = out.ancestors().nth(3) else { return };
    let src = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("lib").join("libmpv-2.dll");
    let dst = profile_dir.join("libmpv-2.dll");
    let need = match (fs::metadata(&src), fs::metadata(&dst)) {
        (Ok(a), Ok(b)) => a.len() != b.len(),
        (Ok(_), Err(_)) => true,
        _ => false,
    };
    if need {
        let _ = fs::copy(&src, &dst);
    }
}
