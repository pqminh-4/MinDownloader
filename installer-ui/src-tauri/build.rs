use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=icons");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=payload/min-downloader-nsis.exe");
    println!("cargo:rerun-if-changed=payload/browser-extension.zip");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let profile = env::var("PROFILE").unwrap_or_else(|_| "debug".to_string());

    let nsis_path = manifest_dir.join("payload").join("min-downloader-nsis.exe");
    let ext_path = manifest_dir.join("payload").join("browser-extension.zip");

    let has_nsis = nsis_path.is_file();
    let has_ext = ext_path.is_file();

    if profile == "release" && (!has_nsis || !has_ext) {
        panic!(
            "Missing release installer payloads ({} / {}). Run `python scripts/prepare-installer-payload.py` before building release.",
            nsis_path.display(),
            ext_path.display()
        );
    }

    let nsis_expr = if has_nsis {
        format!("include_bytes!({:?})", nsis_path.to_string_lossy())
    } else {
        println!(
            "cargo:warning=Using empty dev/test placeholder for NSIS_PAYLOAD (run `python scripts/prepare-installer-payload.py` for real payloads)"
        );
        "&[]".to_string()
    };

    let ext_expr = if has_ext {
        format!("include_bytes!({:?})", ext_path.to_string_lossy())
    } else {
        "&[]".to_string()
    };

    let generated = format!(
        "static NSIS_PAYLOAD: &[u8] = {nsis_expr};\nstatic EXTENSION_ZIP: &[u8] = {ext_expr};\n"
    );
    fs::write(out_dir.join("payloads.rs"), generated).expect("write generated payloads.rs");

    tauri_build::build()
}
