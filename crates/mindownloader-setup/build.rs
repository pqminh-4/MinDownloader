fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        let icon_path = "../../assets/icons/icon.ico";
        if std::path::Path::new(icon_path).exists() {
            res.set_icon(icon_path);
        }
        let ver = env!("CARGO_PKG_VERSION");
        res.set("ProductName", "Min Downloader Setup");
        res.set(
            "FileDescription",
            &format!("Min Downloader {ver} GlassSetup — Pure Rust Native Windows Installer"),
        );
        res.set("CompanyName", "MinStudio · Quốc Minh");
        res.set("FileVersion", &format!("{ver}.0"));
        res.set("ProductVersion", ver);
        res.set_manifest(&format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="{ver}.0" processorArchitecture="amd64" name="MinStudio.MinDownloaderSetup" type="win32"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>"#
        ));
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource compile skipped: {e}");
        }
    }
}
