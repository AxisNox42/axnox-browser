// Lepton CEF prototype: one exe (lepton.exe) runs the browser process and every engine
// subprocess (renderer, GPU, utility), so Task Manager shows only "Lepton".
// Usage: lepton.exe [--url=https://...] [--data=<folder>] [--lean]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use cef::*;
use std::sync::{Arc, Mutex};

fn main() {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args = args::Args::new();
    let cmd = args.as_cmd_line().expect("command line");

    // Subprocesses (renderer, gpu-process, utility...) are this same exe started with --type=.
    // execute_process runs them and returns their exit code; the browser process gets -1.
    eprintln!("[proto] pid {} start", std::process::id());
    let ret = execute_process(Some(args.as_main_args()), None, std::ptr::null_mut());
    if ret >= 0 {
        std::process::exit(ret);
    }

    let data = switch(&cmd, "data").unwrap_or_else(|| {
        std::env::temp_dir().join("lepton-cef-proto").to_string_lossy().into_owned()
    });
    let settings = Settings {
        no_sandbox: 1,
        root_cache_path: CefString::from(data.as_str()),
        cache_path: CefString::from(format!("{data}\\profile").as_str()),
        locale: CefString::from("ko"),
        ..Default::default()
    };
    let mut app = ProtoApp::new(Arc::new(Mutex::new(Vec::new())));
    assert_eq!(initialize(Some(args.as_main_args()), Some(&settings), Some(&mut app), std::ptr::null_mut()), 1);
    eprintln!("[proto] initialized");
    run_message_loop();
    eprintln!("[proto] loop done");
    shutdown();
}

fn switch(cmd: &CommandLine, name: &str) -> Option<String> {
    let n = CefString::from(name);
    if cmd.has_switch(Some(&n)) != 1 {
        return None;
    }
    Some(CefString::from(&cmd.switch_value(Some(&n))).to_string())
}

type Browsers = Arc<Mutex<Vec<Browser>>>;

// Same engine flags Lepton gives WebView2 today (app/src/webview/windows.rs BROWSER_ARGS),
// so the memory comparison is fair. --lean adds CEF-only trims.
const FLAGS: &[(&str, Option<&str>)] = &[
    ("disable-background-networking", None),
    ("disable-component-update", None),
    ("process-per-site", None),
    ("disable-features", Some("Translate,OptimizationHints,OptimizationGuideModelDownloading,MediaRouter,DialMediaRouteProvider,InterestFeedContentSuggestions,AutofillServerCommunication")),
];

wrap_app! {
    struct ProtoApp {
        browsers: Browsers,
    }

    impl App {
        fn on_before_command_line_processing(&self, process_type: Option<&CefString>, command_line: Option<&mut CommandLine>) {
            let (Some(cl), true) = (command_line, process_type.map(|t| t.to_string().is_empty()).unwrap_or(true)) else { return };
            if std::env::var_os("PROTO_NOFLAGS").is_some() { return; }
            let skip = std::env::var("PROTO_SKIP").unwrap_or_default();
            for (k, v) in FLAGS {
                if skip.split(',').any(|x| x == *k) { continue; }
                match v {
                    Some(v) => { let mut v = if *k == "disable-features" { std::env::var("PROTO_FEATURES").unwrap_or(v.to_string()) } else { v.to_string() };
                        // CEF puts its own list in --disable-features; replacing it crashes Chrome style, so add to it
                        let name = CefString::from(*k);
                        if cl.has_switch(Some(&name)) == 1 {
                            let cur = CefString::from(&cl.switch_value(Some(&name))).to_string();
                            if std::env::var_os("PROTO_LOGFEAT").is_some() { eprintln!("[proto] existing {k}={cur}"); }
                            if !cur.is_empty() { v = format!("{cur},{v}"); }
                        } cl.append_switch_with_value(Some(&CefString::from(*k)), Some(&CefString::from(v.as_str()))) }
                    None => cl.append_switch(Some(&CefString::from(*k))),
                }
            }
            if cl.has_switch(Some(&CefString::from("lean"))) == 1 {
                cl.append_switch_with_value(Some(&CefString::from("renderer-process-limit")), Some(&CefString::from("4")));
                cl.append_switch(Some(&CefString::from("disable-extensions-http-throttling")));
            }
            // tests run muted (CLAUDE.md 1.3)
            cl.append_switch(Some(&CefString::from("mute-audio")));
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(ProtoBrowserProcess::new(self.browsers.clone()))
        }
    }
}

wrap_browser_process_handler! {
    struct ProtoBrowserProcess {
        browsers: Browsers,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            eprintln!("[proto] context initialized");
            let cmd = command_line_get_global().expect("global command line");
            let urls = switch(&cmd, "url").unwrap_or_else(|| "https://example.com/".into());
            let urls: Vec<&str> = urls.split('|').collect();
            // test mode: the window lives far off screen and never activates (CLAUDE.md 1.4)
            let test = std::env::var_os("AXNOX_TEST_DESKTOP").is_some();
            let hide_others = cmd.has_switch(Some(&CefString::from("hide-others"))) == 1;
            for (i, url) in urls.iter().enumerate() {
                let style = if cmd.has_switch(Some(&CefString::from("alloy"))) == 1 { RuntimeStyle::ALLOY } else { RuntimeStyle::CHROME };
                let info = WindowInfo { runtime_style: style, ..Default::default() };
                let info = if test {
                    // like real Lepton: the page is a child of our own window. Here that window
                    // is parked off screen and shown without activation, so nothing ever comes forward.
                    let host = test_host();
                    info.set_as_child(sys::HWND(host as *mut sys::HWND__), &Rect { x: 0, y: 0, width: 1280, height: 800 })
                } else {
                    info.set_as_popup(Default::default(), "Lepton (CEF proto)")
                };
                // like Lepton's tab strip: only the last page is "in front"
                let hide = hide_others && i + 1 < urls.len();
                let mut client = ProtoClient::new(self.browsers.clone(), hide);
                eprintln!("[proto] create {url} hide={hide}");
                browser_host_create_browser(
                    Some(&info),
                    if cmd.has_switch(Some(&CefString::from("bare"))) == 1 { None } else { Some(&mut client) },
                    Some(&CefString::from(*url)),
                    Some(&BrowserSettings::default()),
                    None,
                    None,
                );
            }
        }
    }
}

wrap_client! {
    struct ProtoClient {
        browsers: Browsers,
        hide: bool,
    }

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(ProtoLifeSpan::new(self.browsers.clone()))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(ProtoLoad::new(self.hide))
        }
    }
}

wrap_load_handler! {
    struct ProtoLoad {
        hide: bool,
    }

    impl LoadHandler {
        fn on_load_end(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _code: i32) {
            eprintln!("[proto] load end");
            if !self.hide || frame.map(|f| f.is_main()).unwrap_or(0) != 1 { return; }
            if let Some(host) = browser.and_then(|b| b.host()) {
                host.was_hidden(1);
            }
        }
    }
}

wrap_life_span_handler! {
    struct ProtoLifeSpan {
        browsers: Browsers,
    }

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            eprintln!("[proto] after created");
            if let Some(b) = browser { self.browsers.lock().unwrap().push(b.clone()); }
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            let Some(b) = browser else { return };
            let mut list = self.browsers.lock().unwrap();
            list.retain(|x| x.is_same(Some(&mut b.clone())) == 0);
            if list.is_empty() { quit_message_loop(); }
        }
    }
}

#[cfg(windows)]
fn test_host() -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let title: Vec<u16> = "Lepton CEF proto (test)\0".encode_utf16().collect();
    unsafe {
        let h = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            -32000, -32000, 1280, 800,
            std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null(),
        );
        ShowWindow(h, SW_SHOWNOACTIVATE);
        h
    }
}
