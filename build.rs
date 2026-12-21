fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();
        if std::path::Path::new("assets/AppIcon.ico").exists() {
            res.set_icon("assets/AppIcon.ico");
        }
        let ver = env!("CARGO_PKG_VERSION");
        res.set("FileDescription", "STORM TRANSLATE GAMES AGENT");
        res.set("ProductName", "STORM TRANSLATE GAMES AGENT");
        res.set("OriginalFilename", "storm_translate_games_agent.exe");
        res.set("CompanyName", "STORM TEAM");
        res.set("FileVersion", ver);
        res.set("ProductVersion", ver);
        res.set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="*" name="STORM.TranslateGamesAgent" type="win32"/>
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
</assembly>"#,
        );
        if let Err(e) = res.compile() {
            println!("cargo:warning=winres failed: {e}");
        }
    }
}
