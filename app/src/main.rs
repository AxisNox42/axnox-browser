#![windows_subsystem = "windows"]
//! AxNox Browser: Slint chrome + system web view pages (WebView2 on Windows, WKWebView on macOS).
#[cfg_attr(target_os = "macos", path = "mac/adblock.rs")]
mod adblock;
mod browser;
mod chrome;
#[cfg_attr(target_os = "macos", path = "mac/default_browser.rs")]
mod default_browser;
#[cfg_attr(target_os = "macos", path = "mac/dropguide.rs")]
mod dropguide;
#[cfg_attr(target_os = "macos", path = "mac/eco.rs")]
mod eco;
#[cfg_attr(target_os = "macos", path = "mac/float.rs")]
mod float;
mod events;
mod log;
#[cfg_attr(target_os = "macos", path = "mac/lean.rs")]
mod lean;
mod pages;
mod panes;
#[cfg_attr(target_os = "macos", path = "mac/platform.rs")]
mod platform;
mod settings_ipc;
#[cfg_attr(target_os = "macos", path = "mac/single.rs")]
mod single;
mod webview;

slint::include_modules!();

use axnox_browser::pack::{load_ui, pack_dir};
use axnox_browser::store::{data_dir, load_json, load_session, Settings};
use browser::{Browser, Options};
use events::{push, Ev};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

thread_local! {
    pub static PACK_WARNINGS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

struct Args {
    ui_dir: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    policy_scale: u64,
    urls: Vec<String>,
}

/// `--ui-dir <dir>` and `--data-dir <dir>` (tests use their own folders),
/// `--policy-scale <n>` (freeze/discard n times sooner), then URLs to open.
fn args() -> Args {
    let mut a = Args { ui_dir: None, data_dir: None, policy_scale: 1, urls: vec![] };
    let mut it = std::env::args().skip(1);
    while let Some(x) = it.next() {
        match x.as_str() {
            "--ui-dir" => a.ui_dir = it.next().map(PathBuf::from),
            "--data-dir" => a.data_dir = it.next().map(PathBuf::from),
            "--policy-scale" => a.policy_scale = it.next().and_then(|v| v.parse().ok()).unwrap_or(1),
            _ => a.urls.push(single::to_url(&x)),
        }
    }
    a
}

fn local_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("AxNox Browser"))
}

fn main() -> Result<(), slint::PlatformError> {
    // the installer registers / unregisters the app as a browser with these
    match std::env::args().nth(1).as_deref() {
        Some("--register") => {
            if let Err(e) = default_browser::register() {
                eprintln!("{e}");
                std::process::exit(1);
            }
            return Ok(());
        }
        Some("--unregister") => {
            default_browser::unregister();
            return Ok(());
        }
        _ => {}
    }
    let a = args();
    let test_desktop = platform::test_desktop().is_some();
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(move |a| {
            // Slint's min-width/height alone does not stop the window from being resized
            // smaller; winit's minimum does (WM_GETMINMAXINFO)
            let a = a.with_min_inner_size(slint::winit_030::winit::dpi::LogicalSize::new(480.0, 440.0));
            // macOS: dark title bar to go with the dark chrome
            #[cfg(target_os = "macos")]
            let a = a.with_theme(Some(slint::winit_030::winit::window::Theme::Dark));
            // test runs: start off screen and inactive; moved to the test desktop when ready
            if test_desktop {
                a.with_position(slint::winit_030::winit::dpi::PhysicalPosition::new(-32000, -32000)).with_active(false)
            } else {
                a
            }
        })
        .select()?;

    let data = a.data_dir.clone().or_else(data_dir).unwrap_or_else(|| PathBuf::from("."));
    // already running on this data folder: hand the links over and stop here
    if single::hand_off(&data, &a.urls) {
        return Ok(());
    }
    let web_data = match &a.data_dir {
        Some(d) => d.join("WebView2"),
        None => local_data().map(|d| d.join("WebView2")).unwrap_or_else(|| data.join("WebView2")),
    };
    let (mut settings, settings_warn): (Settings, _) = load_json(&data.join("settings.json"));
    if settings.upgrade() && data.join("settings.json").exists() {
        let _ = axnox_browser::store::save_json(&data.join("settings.json"), &settings);
    }
    let ui_cfg = load_ui(a.ui_dir.clone().or_else(pack_dir).as_deref(), std::env::var_os("AXNOX_UI_SAFE").is_some());
    PACK_WARNINGS.with(|w| *w.borrow_mut() = ui_cfg.warnings.clone());

    log::init(&data);
    let ui = MainWindow::new()?;
    chrome::apply_theme(&ui, &ui_cfg.theme, settings.animations);
    let pack_layout = ui_cfg.layout_from_pack.then(|| ui_cfg.layout.clone());
    chrome::apply_layout(
        &ui,
        &browser::window_layout(pack_layout.as_ref(), &settings),
        settings.compact,
        settings.tab_layout == "top",
    );
    let mut notices: Vec<String> = settings_warn.into_iter().collect();
    if !ui_cfg.warnings.is_empty() {
        notices.push(format!("UI 팩 경고 {}개 — 설정에서 볼 수 있습니다. {}", ui_cfg.warnings.len(), ui_cfg.warnings[0]));
    }
    ui.set_notice(notices.join(" · ").into());

    // Chrome → queue
    let br = ui.global::<Bridge>();
    br.set_version(env!("CARGO_PKG_VERSION").into());
    br.on_back(|| push(Ev::Back));
    br.on_forward(|| push(Ev::Forward));
    br.on_reload(|| push(Ev::Reload));
    br.on_stop(|| push(Ev::Stop));
    br.on_new_tab(|| push(Ev::NewTab));
    br.on_close_tab(|id| push(Ev::CloseTab(id as u64)));
    br.on_activate_tab(|id| push(Ev::ActivateTab(id as u64)));
    br.on_move_tab(|id, i| push(Ev::MoveTab(id as u64, i.max(0) as usize)));
    br.on_pin_tab(|id, on| push(Ev::PinTab(id as u64, on)));
    br.on_place_tab(|id, i, pinned| push(Ev::PlaceTab(id as u64, i.max(0) as usize, pinned)));
    br.on_remove_tab(|id| push(Ev::RemoveTab(id as u64)));
    br.on_submit(|t| push(Ev::Submit(t.to_string())));
    br.on_command(|t, new| push(Ev::Command(t.to_string(), new)));
    br.on_typing(|t| push(Ev::Typing(t.to_string())));
    br.on_address_focus(|on| push(Ev::AddressFocus(on)));
    br.on_menu(|c| push(Ev::Menu(c.to_string())));
    br.on_panels(|| {});
    br.on_hole(|name, on, x, y, w, h| push(Ev::Hole(name.to_string(), on.then_some([x, y, w, h]))));
    br.on_side_resized(|w, floating| push(Ev::SideResized(w, floating)));
    br.on_divider_moved(|i, pos, done| push(Ev::Divider(i.max(0) as usize, pos, done)));
    br.on_tab_drag_over(|id, x, y| push(Ev::TabDragOver(id as u64, x, y)));
    br.on_tab_drop_page(|id, x, y| push(Ev::TabDropPage(id as u64, x, y)));
    br.on_tab_split(|id, cmd| push(Ev::TabSplit(id as u64, cmd.to_string())));
    br.on_download(|cmd, id| push(Ev::DlCmd(cmd.to_string(), id.max(0) as u64)));
    ui.on_content_changed(|| push(Ev::ContentChanged));
    ui.on_dismiss_notice(|| push(Ev::DismissNotice));

    ui.show()?;
    {
        // minimize / restore: Windows sends a resize either way; ask the window which it is
        use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};
        let w = ui.as_weak();
        ui.window().on_winit_window_event(move |_, ev| {
            if matches!(ev, WindowEvent::Focused(false)) {
                push(Ev::ChromeBlur);
            }
            #[cfg(target_os = "macos")]
            if let WindowEvent::ModifiersChanged(m) = ev {
                let s = m.state();
                webview::set_mods(s.super_key(), s.control_key(), s.shift_key(), s.alt_key());
            }
            if matches!(ev, WindowEvent::Moved(_)) {
                push(Ev::MainMoved);
            }
            // Shortcuts pressed while the keyboard is in the browser's own chrome (the center
            // search bar, a new tab, after a click on the tab list). Inside a page they come
            // from the web engine instead.
            if let WindowEvent::KeyboardInput { event, .. } = ev {
                if event.state.is_pressed() {
                    // Esc closes an open menu or panel (the center search bar handles its own)
                    use slint::winit_030::winit::keyboard::{KeyCode, PhysicalKey};
                    if event.physical_key == PhysicalKey::Code(KeyCode::Escape) {
                        if let Some(ui) = w.upgrade() {
                            let ov = ui.global::<Overlay>();
                            if ov.get_menu_open() || ov.get_tab_menu_id() >= 0 || ov.get_about_open() || ov.get_dl_open() {
                                ov.set_menu_open(false);
                                ov.set_tab_menu_id(-1);
                                ov.set_about_open(false);
                                ov.set_dl_open(false);
                                return EventResult::PreventDefault;
                            }
                        }
                    }
                    if let Some(s) = chrome_key(&event.physical_key).and_then(webview::shortcut) {
                        push(Ev::ChromeKey(s));
                        return EventResult::PreventDefault;
                    }
                }
            }
            // menus are placed from where they were opened: a resize leaves them stranded
            if matches!(ev, WindowEvent::Resized(_)) {
                if let Some(ui) = w.upgrade() {
                    let ov = ui.global::<Overlay>();
                    ov.set_menu_open(false);
                    ov.set_tab_menu_id(-1);
                }
            }
            if matches!(ev, WindowEvent::Resized(_) | WindowEvent::Occluded(_)) {
                if let Some(h) = w.upgrade().and_then(|ui| platform::main_hwnd(ui.window())) {
                    push(Ev::Minimized(platform::is_minimized(h)));
                }
            }
            EventResult::Propagate
        });
    }

    let engine = webview::Engine::new(web_data);
    let b = Rc::new(RefCell::new(Browser::new(
        &ui,
        engine,
        Options { data: data.clone(), settings: settings.clone(), policy_scale: a.policy_scale, pack_layout },
    )));
    {
        let b2 = b.clone();
        events::set_handler(move |ev| match b2.try_borrow_mut() {
            Ok(mut b) => {
                b.handle(ev);
                true
            }
            Err(_) => false,
        });
    }
    // The native window is reachable only once the event loop runs.
    {
        let b2 = b.clone();
        let w = ui.as_weak();
        let bg = ui_cfg.theme.s1;
        let urls = a.urls.clone();
        let restore = settings.restore_session;
        let welcome = !settings.welcome_done && urls.is_empty();
        // links from other apps (the window exists, the event loop hasn't run yet)
        #[cfg(target_os = "macos")]
        default_browser::install_url_handler();
        platform::when_window_ready(ui.as_weak(), move |h| {
            let Some(ui) = w.upgrade() else { return };
            platform::to_test_desktop(h, true);
            platform::style_title_bar(h, (bg.0, bg.1, bg.2));
            single::listen(&data, |urls| push(Ev::Remote(urls)));
            let mut bm = b2.borrow_mut();
            let (session, warn) = load_session(&data.join("session.json"));
            if let Some(w) = warn {
                ui.set_notice(w.into());
            }
            bm.restore(&session, restore, urls.is_empty() && !welcome);
            if welcome {
                bm.open_tab(pages::WELCOME, false, true);
            }
            for u in &urls {
                bm.open_tab(u, false, true);
            }
        });
    }

    {
        let b2 = b.clone();
        ui.window().on_close_requested(move || {
            let Ok(mut b) = b2.try_borrow_mut() else { return slint::CloseRequestResponse::KeepWindowShown };
            if !b.confirm_quit() {
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            b.shutdown();
            let _ = slint::quit_event_loop();
            slint::CloseRequestResponse::HideWindow
        });
    }
    slint::run_event_loop()?;
    b.borrow_mut().shutdown();
    Ok(())
}

/// The Windows virtual-key code of a key the shortcuts use (letters, digits, Tab, F6, comma,
/// backslash, minus).
fn chrome_key(k: &slint::winit_030::winit::keyboard::PhysicalKey) -> Option<u32> {
    use slint::winit_030::winit::keyboard::{KeyCode as K, PhysicalKey};
    let PhysicalKey::Code(c) = k else { return None };
    let letters = [
        K::KeyA, K::KeyB, K::KeyC, K::KeyD, K::KeyE, K::KeyF, K::KeyG, K::KeyH, K::KeyI, K::KeyJ, K::KeyK, K::KeyL, K::KeyM,
        K::KeyN, K::KeyO, K::KeyP, K::KeyQ, K::KeyR, K::KeyS, K::KeyT, K::KeyU, K::KeyV, K::KeyW, K::KeyX, K::KeyY, K::KeyZ,
    ];
    let digits = [K::Digit0, K::Digit1, K::Digit2, K::Digit3, K::Digit4, K::Digit5, K::Digit6, K::Digit7, K::Digit8, K::Digit9];
    if let Some(i) = letters.iter().position(|x| x == c) {
        return Some(0x41 + i as u32);
    }
    if let Some(i) = digits.iter().position(|x| x == c) {
        return Some(0x30 + i as u32);
    }
    Some(match c {
        K::Tab => 0x09,
        K::F6 => 0x75,
        K::F11 => 0x7A,
        K::F1 => 0x70,
        K::Comma => 0xBC,
        K::Backslash => 0xDC,
        K::Minus => 0xBD,
        _ => return None,
    })
}
