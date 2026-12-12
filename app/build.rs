fn main() {
    slint_build::compile("ui/main.slint").expect("slint compile");
    // exe icon (Explorer, shortcuts, Craft); the window icon is set in main.slint
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        // built-in icons, in the order Windows lists them ("Change Icon" on a shortcut: index 0, 1, 2)
        // and the order of app::icons::AppIcon; the first is the default
        res.set_icon_with_id("icons/icon-paper.ico", "1");
        res.set_icon_with_id("icons/icon-dark.ico", "2");
        res.set_icon_with_id("icons/icon-light.ico", "3");
        res.set("ProductName", "Lepton");
        res.set("FileDescription", "Lepton");
        // Windows 10+ compatibility (without it the OS reports itself as Windows 8 to the
        // engine, whose GPU process then crashes on DirectComposition) and common controls 6
        res.set_manifest(MANIFEST);
        res.compile().expect("windows resource");
        // the engine build as a DLL (bootstrap's lepton.exe): the engine may be downloaded later,
        // so libcef.dll loads on first use, from the folder RunWinMain points at
        if std::env::var_os("CARGO_FEATURE_CEF").is_some() {
            println!("cargo:rustc-link-arg-cdylib=/DELAYLOAD:libcef.dll");
            println!("cargo:rustc-link-arg-cdylib=delayimp.lib");
        }
    }
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
      <maxversiontested Id="10.0.18362.0"/>
    </application>
  </compatibility>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="Win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;
