fn main() {
    slint_build::compile("ui/main.slint").expect("slint compile");
    // exe icon (Explorer, shortcuts, Craft); the window icon is set in main.slint
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icons/icon.ico");
        res.set("ProductName", "AxNox Browser");
        res.set("FileDescription", "AxNox Browser");
        res.compile().expect("windows resource");
    }
}
