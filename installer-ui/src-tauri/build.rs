fn main() {
    println!("cargo:rerun-if-changed=icons");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=payload/min-downloader-nsis.exe");
    println!("cargo:rerun-if-changed=payload/browser-extension.zip");
    tauri_build::build()
}
