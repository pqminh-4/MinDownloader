fn main() {
    println!("cargo:rerun-if-changed=../../assets/icons/icon.ico");

    #[cfg(target_os = "windows")]
    {
        // Ensure deep GPUI DirectX 11 render trees have generous 8 MiB thread stack on MSVC Windows.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg=/STACK:8388608");
        }

        let mut res = winresource::WindowsResource::new();
        let icon_path = "../../assets/icons/icon.ico";
        if std::path::Path::new(icon_path).exists() {
            res.set_icon(icon_path);
        }
        let ver = env!("CARGO_PKG_VERSION");
        res.set("ProductName", "Min Downloader");
        res.set(
            "FileDescription",
            &format!(
                "Min Downloader v{ver} — Pure Rust GPUI 32-Stream Download Accelerator (Aether Studio Pro)"
            ),
        );
        res.set("CompanyName", "MinStudio · Quốc Minh");
        res.set("FileVersion", &format!("{ver}.0"));
        res.set("ProductVersion", ver);
        // Note: `gpui` already embeds the Windows PerMonitorV2 DPI manifest (RT_MANIFEST #1).
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource compile skipped: {e}");
        }
    }
}
