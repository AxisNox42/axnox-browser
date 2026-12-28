//! Starting CEF, its message pump on the app's thread, engine options, and the renderer side
//! (the same exe runs as a renderer: there it adds `window.ipc` and the page scripts).
use cef::*;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Unpacked extensions to load at start (Chromium takes them only then): (folder, id).
static EXTENSIONS: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());
/// The sandbox info from bootstrap.exe (the DLL build), else null: no sandbox.
static SANDBOX: std::sync::atomic::AtomicPtr<std::ffi::c_void> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// Run sandboxed (called by the DLL's entry point before anything else).
pub fn set_sandbox(info: *mut std::ffi::c_void) {
    SANDBOX.store(info, std::sync::atomic::Ordering::Relaxed);
}

fn sandbox() -> *mut u8 {
    SANDBOX.load(std::sync::atomic::Ordering::Relaxed).cast()
}
/// Third-party cookies are blocked this run (tracking prevention "strict", read at start).
static THIRD_PARTY_BLOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Tracking prevention for this run: Chromium blocks third-party cookies only with a start-up
/// switch, so a change in Settings takes effect at the next start.
pub fn preload_tracking(level: &str) {
    THIRD_PARTY_BLOCKED.store(level == "strict", std::sync::atomic::Ordering::Relaxed);
}

/// Whether this run blocks third-party cookies.
pub fn third_party_blocked() -> bool {
    THIRD_PARTY_BLOCKED.load(std::sync::atomic::Ordering::Relaxed)
}

thread_local! {
    static ARGS: RefCell<Option<args::Args>> = const { RefCell::new(None) };
    static PUMP: slint::Timer = slint::Timer::default();
    static WORKING: Cell<bool> = const { Cell::new(false) };
    /// When the pump timer fires next (None: not set).
    static DUE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Longest wait between two rounds of engine work: CEF asks for work when it has some, and this
/// catches what it forgets to ask for (its own advice: about 30 times a second).
const PUMP_MAX: Duration = Duration::from_millis(33);

/// Runs this process as an engine helper when it was started as one (`--type=renderer`,
/// `gpu-process`, `utility`, …): returns its exit code. None: this is the browser itself.
/// Must run first in `main`, before anything else touches the process.
pub fn subprocess() -> Option<i32> {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args = args::Args::new();
    let mut app = LeptonApp::new();
    let code = execute_process(Some(args.as_main_args()), Some(&mut app), sandbox());
    if code >= 0 {
        return Some(code);
    }
    ARGS.with(|a| *a.borrow_mut() = Some(args));
    None
}

/// Which extensions the engine loads this time: every one turned on in `extensions.json`.
pub fn preload_extensions(data: &Path) {
    let (mut list, _): (lepton::extensions::List, _) = lepton::store::load_json(&data.join(lepton::store::files::EXTENSIONS));
    // the data folder may just have moved (a rename); the list itself is saved by `extensions::State`
    list.relocate(&data.join(lepton::store::files::EXTENSION_DIR));
    let v = list.on().filter(|r| r.dir.join("manifest.json").is_file()).map(|r| (r.dir.clone(), r.id.clone())).collect();
    *EXTENSIONS.lock().unwrap() = v;
}

/// The ids loaded at start, all on.
pub(crate) fn loaded_extensions() -> Vec<String> {
    EXTENSIONS.lock().unwrap().iter().map(|(_, id)| id.clone()).collect()
}

pub(super) fn start(data: &Path) -> bool {
    let Some(ok) = ARGS.with(|a| {
        let a = a.borrow();
        let args = a.as_ref()?;
        let _ = std::fs::create_dir_all(data);
        let s = |p: &Path| CefString::from(p.to_string_lossy().as_ref());
        let settings = Settings {
            no_sandbox: if sandbox().is_null() { 1 } else { 0 },
            // the app's own arguments are links and our options: Chromium would open its own
            // (hidden) windows for the links. Engine options come from browser_switches.
            command_line_args_disabled: 1,
            external_message_pump: 1,
            multi_threaded_message_loop: 0,
            root_cache_path: s(data),
            cache_path: s(&data.join("Profile")),
            log_file: s(&data.join("engine.log")),
            log_severity: LogSeverity::ERROR,
            locale: CefString::from("ko"),
            accept_language_list: CefString::from("ko-KR,ko,en-US,en"),
            persist_session_cookies: 1,
            background_color: super::BACKGROUND,
            ..Default::default()
        };
        let mut app = LeptonApp::new();
        Some(initialize(Some(args.as_main_args()), Some(&settings), Some(&mut app), sandbox()) == 1)
    }) else {
        return false;
    };
    if ok {
        super::scheme::register();
        schedule(0);
    }
    ok
}

/// After every page is gone: lets the engine finish closing them, then stops it.
pub fn finish() {
    super::client::close_all();
    let until = std::time::Instant::now() + Duration::from_secs(3);
    while super::client::live() > 0 && std::time::Instant::now() < until {
        do_message_loop_work();
        std::thread::sleep(Duration::from_millis(5));
    }
    PUMP.with(|t| t.stop());
    shutdown();
}

/// Engine work in `delay_ms` (0: as soon as the event loop is free).
fn schedule(delay_ms: i64) {
    let d = Duration::from_millis(delay_ms.max(0) as u64).min(PUMP_MAX);
    let at = Instant::now() + d;
    // the engine asks very often: a later request must not push back the one already set
    if DUE.with(Cell::get).is_some_and(|due| due <= at) {
        return;
    }
    DUE.with(|c| c.set(Some(at)));
    PUMP.with(|t| t.start(slint::TimerMode::SingleShot, d, work));
}

fn work() {
    DUE.with(|c| c.set(None));
    // a dialog's own message loop can bring us back here while the engine is working
    if WORKING.with(|w| w.replace(true)) {
        schedule(0);
        return;
    }
    do_message_loop_work();
    WORKING.with(|w| w.set(false));
    // the fallback round, unless the engine asked for an earlier one meanwhile
    schedule(PUMP_MAX.as_millis() as i64);
}

/// Whether the PC has an AMD GPU (PCI vendor 1002). Its driver lays out decoded AV1/VP9 frames
/// with padding Chromium doesn't expect when the height isn't a multiple of 8: shown without a
/// copy, the colour of the top 4-12 rows is garbage (a green line over YouTube videos). With
/// Chromium's own driver switch for it the frame is copied on the GPU first; decoding stays in
/// hardware. Smoke: `video-edge`.
fn amd_gpu() -> bool {
    use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
    (0..32)
        .map_while(|i| {
            let mut d = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            unsafe { EnumDisplayDevicesW(None, i, &mut d, 0) }.as_bool().then_some(d)
        })
        .any(|d| String::from_utf16_lossy(&d.DeviceID).to_ascii_uppercase().contains("VEN_1002"))
}

/// Adds to `--enable-features` (a second switch of the same name would replace the first).
fn add_feature(cl: &mut CommandLine, feature: &str) {
    let name = CefString::from("enable-features");
    let cur = if cl.has_switch(Some(&name)) == 1 { CefString::from(&cl.switch_value(Some(&name))).to_string() } else { String::new() };
    let all = if cur.is_empty() { feature.to_string() } else { format!("{cur},{feature}") };
    cl.append_switch_with_value(Some(&name), Some(&CefString::from(all.as_str())));
}

/// Engine options for Lutra (the same ones WebView2 got, where Chromium has them).
fn browser_switches(cl: &mut CommandLine) {
    let add = |cl: &mut CommandLine, k: &str, v: Option<&str>| match v {
        Some(v) => cl.append_switch_with_value(Some(&CefString::from(k)), Some(&CefString::from(v))),
        None => cl.append_switch(Some(&CefString::from(k))),
    };
    // CEF puts its own list in --disable-features (things that break an embedded browser):
    // replacing it crashes the engine at the first page, so ours goes after it
    let ours = "Translate,OptimizationHints,OptimizationGuideModelDownloading,MediaRouter,DialMediaRouteProvider,InterestFeedContentSuggestions,AutofillServerCommunication";
    let name = CefString::from("disable-features");
    let cur = if cl.has_switch(Some(&name)) == 1 { CefString::from(&cl.switch_value(Some(&name))).to_string() } else { String::new() };
    let all = if cur.is_empty() { ours.to_string() } else { format!("{cur},{ours}") };
    add(cl, "disable-features", Some(&all));
    // YouTube asks for the list of cameras, which starts a process of its own (about 30 MB) for
    // as long as Lutra runs: that work is done in the main process
    // instead, where it also stays out of the AMD driver the separate process crashed in
    add_feature(cl, "RunVideoCaptureServiceInBrowserProcess");
    // video already loaded is kept in memory, 150 MB of it by default
    add(cl, "mse-video-buffer-size-limit-mb", Some(&crate::tuning::VIDEO_BUFFER_MB.to_string()));
    add(cl, "disable-background-networking", None);
    // Chromium must never open windows of its own (a start page, last session's windows):
    // every page is one the app made
    add(cl, "no-startup-window", None);
    add(cl, "disable-session-crashed-bubble", None);
    add(cl, "disable-component-update", None);
    // tabs of the same site share one renderer
    add(cl, "process-per-site", None);
    // tracking prevention "strict": every third-party cookie (the profile preference for it
    // can't be set from here, and the DevTools one doesn't stop cookies)
    if third_party_blocked() {
        add(cl, "test-third-party-cookie-phaseout", None);
    }
    // pages kept whole for the back button cost a renderer each (about 200 MB after YouTube)
    add(cl, "disable-back-forward-cache", None);
    if amd_gpu() {
        add(cl, "disable_dxgi_zero_copy_video", None);
    }
    let ext: Vec<String> = EXTENSIONS.lock().unwrap().iter().map(|(d, _)| d.to_string_lossy().into_owned()).collect();
    if !ext.is_empty() {
        add(cl, "load-extension", Some(&ext.join(",")));
    }
    // the test tools pass engine options the WebView2 way (debug port, muted sound): honour them
    if let Ok(more) = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS") {
        for a in more.split_whitespace() {
            let a = a.trim_start_matches("--");
            match a.split_once('=') {
                Some(("enable-features", v)) => add_feature(cl, v),
                Some((k, v)) if k != "disable-features" => add(cl, k, Some(v)),
                None if !a.is_empty() => add(cl, a, None),
                _ => {}
            }
        }
    }
}

wrap_app! {
    struct LeptonApp;

    impl App {
        fn on_before_command_line_processing(&self, process_type: Option<&CefString>, command_line: Option<&mut CommandLine>) {
            let browser = process_type.map(|t| t.to_string().is_empty()).unwrap_or(true);
            if let (true, Some(cl)) = (browser, command_line) {
                browser_switches(cl);
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(LeptonBrowserProcess::new())
        }

        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(LeptonRenderer::new())
        }
    }
}

/// The downloaded engine's folder (unset when the engine sits next to the exe).
static ENGINE_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
/// The switch engine processes get it with.
pub const ENGINE_DIR_SWITCH: &str = "lepton-engine-dir";

pub fn set_engine_dir(dir: std::path::PathBuf) {
    let _ = ENGINE_DIR.set(dir);
}

wrap_browser_process_handler! {
    struct LeptonBrowserProcess;

    impl BrowserProcessHandler {
        fn on_schedule_message_pump_work(&self, delay_ms: i64) {
            // may come from any engine thread: the timer lives on the app's thread
            let _ = slint::invoke_from_event_loop(move || schedule(delay_ms));
        }

        fn default_client(&self) -> Option<Client> {
            Some(Stray::new())
        }

        // the sandbox gives engine processes almost no environment, so they couldn't find a
        // downloaded engine themselves: tell them where it is (read in dll.rs)
        fn on_before_child_process_launch(&self, command_line: Option<&mut CommandLine>) {
            if let (Some(cl), Some(dir)) = (command_line, ENGINE_DIR.get()) {
                cl.append_switch_with_value(Some(&CefString::from(ENGINE_DIR_SWITCH)), Some(&CefString::from(dir.to_string_lossy().as_ref())));
            }
        }
    }
}

// A page Chromium made by itself (not through the app): hidden and closed at once.
wrap_client! {
    struct Stray;

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(StrayLife::new())
        }
    }
}

wrap_life_span_handler! {
    struct StrayLife;

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let Some(b) = browser else { return };
            crate::log::line("cef: closed a window Chromium opened by itself");
            if let Some(h) = b.host() {
                let w = h.window_handle();
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(windows::Win32::Foundation::HWND(w.0 as *mut _), windows::Win32::UI::WindowsAndMessaging::SW_HIDE);
                }
                h.close_browser(1);
            }
        }
    }
}

// ---- renderer side (this exe started with --type=renderer) ----

thread_local! {
    /// Extra page script per browser (an extension popup's), by browser id.
    static EXTRA: RefCell<std::collections::HashMap<i32, String>> = RefCell::new(Default::default());
}

wrap_render_process_handler! {
    struct LeptonRenderer;

    impl RenderProcessHandler {
        fn on_browser_created(&self, browser: Option<&mut Browser>, extra_info: Option<&mut DictionaryValue>) {
            let (Some(b), Some(x)) = (browser, extra_info) else { return };
            let key = CefString::from("ext");
            if x.has_key(Some(&key)) == 1 {
                let js = CefString::from(&x.string(Some(&key))).to_string();
                EXTRA.with(|e| e.borrow_mut().insert(b.identifier(), js));
            }
        }

        fn on_browser_destroyed(&self, browser: Option<&mut Browser>) {
            if let Some(b) = browser {
                EXTRA.with(|e| e.borrow_mut().remove(&b.identifier()));
            }
        }

        fn on_context_created(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, context: Option<&mut V8Context>) {
            let (Some(b), Some(f), Some(ctx)) = (browser, frame, context) else { return };
            let Some(global) = ctx.global() else { return };
            // window.ipc.postMessage(text): what wry gave WebView2 pages
            let mut handler = IpcHandler::new();
            if let (Some(mut obj), Some(mut func)) = (
                v8_value_create_object(None, None),
                v8_value_create_function(Some(&CefString::from("postMessage")), Some(&mut handler)),
            ) {
                obj.set_value_bykey(Some(&CefString::from("postMessage")), Some(&mut func), V8Propertyattribute::default());
                global.set_value_bykey(Some(&CefString::from("ipc")), Some(&mut obj), V8Propertyattribute::default());
            }
            let main = f.is_main() == 1;
            let run = |code: &str| {
                let mut ret = None;
                let mut exc = None;
                ctx.eval(Some(&CefString::from(code)), Some(&CefString::from("lutra://inject")), 0, Some(&mut ret), Some(&mut exc));
            };
            run(super::AUDIO_JS);
            if main {
                run(super::DIRTY_JS);
                run(super::CANVAS_JS);
                run(super::STORE_JS);
                run(super::FIND_JS);
                if let Some(js) = EXTRA.with(|e| e.borrow().get(&b.identifier()).cloned()) {
                    run(&js);
                }
                // which process draws this page: for efficiency mode
                if let Some(mut m) = process_message_create(Some(&CefString::from("pid"))) {
                    if let Some(a) = m.argument_list() {
                        a.set_int(0, std::process::id() as i32);
                    }
                    f.send_process_message(ProcessId::BROWSER, Some(&mut m));
                }
            }
        }
    }
}

wrap_v8_handler! {
    struct IpcHandler;

    impl V8Handler {
        fn execute(&self, _name: Option<&CefString>, _object: Option<&mut V8Value>, arguments: Option<&[Option<V8Value>]>, _retval: Option<&mut Option<V8Value>>, _exception: Option<&mut CefString>) -> i32 {
            let body = arguments
                .and_then(|a| a.first().cloned().flatten())
                .map(|v| CefString::from(&v.string_value()).to_string())
                .unwrap_or_default();
            let Some(ctx) = v8_context_get_current_context() else { return 1 };
            let Some(f) = ctx.frame() else { return 1 };
            if let Some(mut m) = process_message_create(Some(&CefString::from("ipc"))) {
                if let Some(a) = m.argument_list() {
                    a.set_string(0, Some(&CefString::from(body.as_str())));
                    a.set_string(1, Some(&CefString::from(&f.url())));
                }
                f.send_process_message(ProcessId::BROWSER, Some(&mut m));
            }
            1
        }
    }
}
