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
        res.compile().expect("windows resource");
    }
}
