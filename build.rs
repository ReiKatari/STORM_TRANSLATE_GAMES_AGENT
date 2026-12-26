fn main() {
    println!("cargo:rerun-if-changed=assets/AppIcon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();
        if std::path::Path::new("assets/AppIcon.ico").exists() {
            res.set_icon("assets/AppIcon.ico");
        }
        let ver = env!("CARGO_PKG_VERSION");
        let win_ver = format!("{ver}.0");
        res.set("FileDescription", "STORM TRANSLATE GAMES AGENT");
        res.set("ProductName", "STORM TRANSLATE GAMES AGENT");
        res.set("OriginalFilename", "STORM TRANSLATE GAMES AGENT.exe");
        res.set("CompanyName", "STORM TEAM");
        res.set("FileVersion", &win_ver);
        res.set("ProductVersion", ver);
        res.set_manifest(&format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="{win_ver}" processorArchitecture="*" name="STORM.TranslateGamesAgent" type="win32"/>
  <description>STORM TRANSLATE GAMES AGENT</description>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>"#
        ));
        if let Err(e) = res.compile() {
            if std::env::var("PROFILE").as_deref() == Ok("release") {
                panic!("winres resource compilation failed in release profile: {e}");
            }
            println!("cargo:warning=winres failed: {e}");
        }
    }
}
