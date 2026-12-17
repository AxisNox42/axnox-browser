#[cfg(target_os = "macos")]
#[path = "mac/adblock.rs"]
mod adblock;
mod app_icon;
mod browser;
mod chrome;
mod clipboard;
mod cursor;
#[cfg_attr(target_os = "macos", path = "mac/default_browser.rs")]
mod default_browser;
#[cfg_attr(target_os = "macos", path = "mac/dropguide.rs")]
mod dropguide;
#[cfg_attr(target_os = "macos", path = "mac/eco.rs")]
#[cfg_attr(all(windows, feature = "cef"), path = "cef/eco.rs")]
mod eco;
#[cfg_attr(target_os = "macos", path = "mac/float.rs")]
mod float;
mod frame;
mod events;
#[cfg_attr(target_os = "macos", path = "mac/extensions.rs")]
#[cfg_attr(all(windows, feature = "cef"), path = "cef/extensions.rs")]
mod extensions;
mod engine_fetch;
mod fetch;
mod log;
#[cfg_attr(target_os = "macos", path = "mac/lean.rs")]
#[cfg_attr(all(windows, feature = "cef"), path = "cef/lean.rs")]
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

use lepton::pack::{load_ui, pack_dir};
use lepton::drag::TabList;
use lepton::menus::{main_menu, tab_menu, TabState};
use lepton::split::Rect;
use lepton::tuning;
use lepton::store::{files, load_json, load_session, Settings};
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
            // a restart into the downloaded engine: the old process must be gone first
            "--wait-pid" => {
                if let Some(pid) = it.next().and_then(|v| v.parse().ok()) {
                    #[cfg(windows)]
                    engine_fetch::wait_for(pid);
                    #[cfg(not(windows))]
                    let _: u32 = pid;
                }
            }
            _ => a.urls.push(single::to_url(&x)),
        }
    }
    a
}

/// `%LOCALAPPDATA%\Lepton` (the web engine's profile), moved from the old name once.
fn local_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| lepton::store::move_old_dir(&PathBuf::from(p)))
}

fn main() -> Result<(), slint::PlatformError> {
    // the same exe runs the engine's helper processes (renderer, GPU, …): those stop here
    #[cfg(all(windows, feature = "cef"))]
    if let Some(code) = webview::subprocess() {
        std::process::exit(code);
    }
    // test runs: note the user's window first, to give the foreground back if ours takes it
    #[cfg(windows)]
    platform::remember_user_window();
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
            let a = a.with_min_inner_size(slint::winit_030::winit::dpi::LogicalSize::new(tuning::WINDOW_MIN.0, tuning::WINDOW_MIN.1));
            // Windows: our own title bar (frame.rs); without the system one from the start,
            // with the system shadow kept
            #[cfg(windows)]
            let a = {
                use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
                a.with_decorations(false).with_undecorated_shadow(true)
            };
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

    // %APPDATA%\Lepton; the first start after the rename moves %APPDATA%\AxNox Browser here
    let data = a
        .data_dir
        .clone()
        .or_else(|| lepton::store::config_root().map(|r| lepton::store::move_old_dir(&r)))
        .unwrap_or_else(|| PathBuf::from("."));
    // already running on this data folder (or still starting / closing): hand the links over
    // and stop here
    if single::claim(&data, &a.urls) {
        return Ok(());
    }
    let web_data = match &a.data_dir {
        Some(d) => d.join(files::ENGINE),
        None => local_data().map(|d| d.join(files::ENGINE)).unwrap_or_else(|| data.join(files::ENGINE)),
    };
    // CEF keeps its own profile next to WebView2's (the two can't share one)
    #[cfg(all(windows, feature = "cef"))]
    let web_data = web_data.with_file_name("CEF");
    let (mut settings, settings_warn): (Settings, _) = load_json(&data.join(files::SETTINGS));
    if settings.upgrade() && data.join(files::SETTINGS).exists() {
        let _ = lepton::store::save_json(&data.join(files::SETTINGS), &settings);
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
        settings.tabs_top(),
    );
    let mut notices: Vec<String> = settings_warn.into_iter().collect();
    if !ui_cfg.warnings.is_empty() {
        notices.push(format!("UI 팩 경고 {}개 — 설정에서 볼 수 있습니다. {}", ui_cfg.warnings.len(), ui_cfg.warnings[0]));
    }
    ui.set_notice(notices.join(" · ").into());

    // Chrome → queue
    let br = ui.global::<Bridge>();
    frame::connect(&ui);
    br.set_app_name(lepton::APP_NAME.into());
    app_icon::select(&settings.app_icon);
    br.set_app_icon(app_icon::image());
    app_icon::use_shell(a.data_dir.is_none());
    if a.data_dir.is_none() {
        // shortcuts: the chosen icon (an update reinstalls them with the default one), and the
        // ones to the old AxNox Browser exe moved here
        app_icon::apply_to_shell(app_icon::current());
    }
    br.set_engine_name(webview::ENGINE_NAME.into());
    br.set_version(env!("CARGO_PKG_VERSION").into());
    br.on_back(|| push(Ev::Back));
    br.on_forward(|| push(Ev::Forward));
    br.on_reload(|| push(Ev::Reload));
    br.on_stop(|| push(Ev::Stop));
    br.on_new_tab(|| push(Ev::NewTab));
    br.on_open_settings(|| push(Ev::Menu(lepton::menus::Cmd::Settings)));
    br.on_engine_action(|| push(Ev::EngineCmd(browser::engine::EngineCmd::Action)));
    br.on_engine_hide(|| push(Ev::EngineCmd(browser::engine::EngineCmd::Hide)));
    br.on_close_tab(|id| push(Ev::CloseTab(id as u64)));
    br.on_activate_tab(|id| push(Ev::ActivateTab(id as u64)));
    br.on_close_group(|id| push(Ev::CloseGroup(id as u64)));
    br.on_clear_temporary(|| push(Ev::ClearTemporary));
    br.on_tab_drag(|d| push(Ev::TabDrag(tab_drag(d))));
    br.on_tab_drop(|d| push(Ev::TabDrop(tab_drag(d))));
    br.on_tab_drag_cancel(|| push(Ev::TabDragCancel));
    br.on_edit_address(|| push(Ev::EditAddress));
    // the menu a tab was right-clicked for, as drawn: a pick only tells the row
    let open_menu = Rc::new(RefCell::new(vec![]));
    {
        let (m, w) = (open_menu.clone(), ui.as_weak());
        br.on_tab_menu_opening(move |saved, grouped, floating| {
            let entries = tab_menu(TabState { saved, grouped, floating }, chrome::MAC);
            if let Some(ui) = w.upgrade() {
                ui.global::<Bridge>().set_tab_menu_rows(chrome::menu_model(&entries));
            }
            *m.borrow_mut() = entries.iter().map(|e| e.cmd).collect();
        });
    }
    br.on_tab_menu_pick(move |id, row| {
        if let Some(&cmd) = open_menu.borrow().get(row.max(0) as usize) {
            push(Ev::TabMenu(id as u64, cmd));
        }
    });
    br.on_page_menu_pick(|row| push(Ev::PageMenuPick(row.max(0) as usize)));
    br.on_page_menu_key(|k| push(Ev::PageMenuKey(k.to_string())));
    br.on_page_menu_closed(|| push(Ev::PageMenuClosed));
    br.on_find_changed(|t| push(Ev::FindText(t.to_string())));
    br.on_find_step(|forward| push(Ev::FindStep(forward)));
    br.on_find_closed(|| push(Ev::FindClosed));
    br.on_command(|t, new| push(Ev::Command(t.to_string(), new)));
    br.on_typing(|t| push(Ev::Typing(t.to_string())));
    br.on_address_focus(|on| push(Ev::AddressFocus(on)));
    br.on_menu_pick(|row| {
        // rows are the same commands whatever the state (only labels change)
        if let Some(e) = main_menu(false, false, chrome::MAC).get(row.max(0) as usize) {
            push(Ev::Menu(e.cmd));
        }
    });
    br.on_open_notices(|| push(Ev::OpenNotices));
    br.on_hole(|name, on, x, y, w, h| push(Ev::Hole(name.to_string(), on.then_some([x, y, w, h]))));
    br.on_side_resized(|w, floating| push(Ev::SideResized(w, floating)));
    br.on_divider_moved(|i, pos, done| push(Ev::Divider(i.max(0) as usize, pos, done)));
    br.on_download(|cmd, id| push(Ev::DlCmd(cmd, id.max(0) as u64)));
    br.on_extension(|row| push(Ev::ExtPick(row)));
    ui.on_content_changed(|| push(Ev::ContentChanged));
    ui.on_dismiss_notice(|| push(Ev::DismissNotice));

    ui.show()?;
    frame::shown(&ui);
    cursor::start(&ui);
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
            // the title bar's maximize / restore button
            if matches!(ev, WindowEvent::Resized(_)) {
                if let Some(ui) = w.upgrade() {
                    let m = ui.window().is_maximized();
                    if ui.get_win_maximized() != m {
                        ui.set_win_maximized(m);
                    }
                }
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
                            if ov.get_menu_open() || ov.get_tab_menu_id() >= 0 || ov.get_about_open() || ov.get_dl_open() || ov.get_ext_open() || ov.get_ext_popup_open() {
                                ov.set_menu_open(false);
                                ov.set_tab_menu_id(-1);
                                ov.set_about_open(false);
                                ov.set_dl_open(false);
                                ov.set_ext_open(false);
                                ov.set_ext_popup_open(false);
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
                    ov.set_page_menu_open(false);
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

    #[cfg(all(windows, feature = "cef"))]
    webview::preload_extensions(&data);
    #[cfg(all(windows, feature = "cef"))]
    webview::preload_tracking(&settings.tracking);
    let engine = webview::Engine::new(web_data);
    let b = Rc::new(RefCell::new(Browser::new(
        &ui,
        engine,
        Options { data: data.clone(), settings: settings.clone(), policy_scale: a.policy_scale, pack_layout, theme: ui_cfg.theme.clone(), data_dir: a.data_dir.clone() },
    )));
    {
        let b2 = b.clone();
        events::set_handler(move |ev| match b2.try_borrow_mut() {
            Ok(mut b) => {
                b.handle(ev);
                Ok(())
            }
            Err(_) => Err(ev),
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
        let version = env!("CARGO_PKG_VERSION");
        // after an update: what changed, once (a new install gets the first-run page instead)
        let news = urls.is_empty() && settings.news_due(version, pages::has_news(version));
        let news_mark = (welcome || news) && settings.news_seen != version;
        // links from other apps (the window exists, the event loop hasn't run yet)
        #[cfg(target_os = "macos")]
        default_browser::install_url_handler();
        platform::when_window_ready(ui.as_weak(), move |h| {
            let Some(ui) = w.upgrade() else { return };
            platform::to_test_desktop(h, true);
            platform::style_title_bar(h, (bg.0, bg.1, bg.2));
            single::listen(&data, |urls| push(Ev::Remote(urls)));
            // the WebView2 build fetches the Lepton engine; the engine build tidies older versions
            if engine_fetch::wanted() {
                engine_fetch::start();
            } else if cfg!(feature = "cef") {
                std::thread::spawn(|| lepton::engine_pkg::cleanup_old(&lepton::engine_pkg::root(), &lepton::engine_pkg::builtin().version));
            }
            let mut bm = b2.borrow_mut();
            let (session, warn) = load_session(&data.join(files::SESSION));
            if let Some(w) = warn {
                ui.set_notice(w.into());
            }
            bm.restore(&session, restore, urls.is_empty() && !welcome && !news);
            if welcome {
                bm.open_tab(pages::WELCOME, false, true);
            }
            if news {
                bm.open_tab(pages::NEWS, false, true);
            }
            if news_mark {
                let mut s = bm.settings.clone();
                s.news_seen = version.to_string();
                bm.apply_settings(s);
            }
            for u in &urls {
                bm.open_tab(u, false, true);
            }
            push(Ev::Flush);
        });
    }

    {
        let b2 = b.clone();
        ui.window().on_close_requested(move || {
            log::line("main window: close requested");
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
    log::line("event loop ended");
    // a closed Lepton must really be gone soon: while this process lives it keeps the engine
    // profile, and a link opened from another app then starts a Lepton whose engine can't start
    #[cfg(windows)]
    exit_watchdog();
    let t = std::time::Instant::now();
    b.borrow_mut().shutdown();
    log::line(&format!("app shutdown {} ms", t.elapsed().as_millis()));
    #[cfg(all(windows, feature = "cef"))]
    webview::finish();
    log::line(&format!("engine stopped {} ms", t.elapsed().as_millis()));
    Ok(())
}

/// Ends the process if closing takes longer than this (what's left to save is saved by then).
#[cfg(windows)]
fn exit_watchdog() {
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(6);
    std::thread::spawn(|| {
        std::thread::sleep(LIMIT);
        log::line("closing took too long: ending the process");
        unsafe {
            let _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 0);
        }
    });
}

fn tab_drag(d: DragData) -> events::TabDrag {
    events::TabDrag {
        id: d.id as u64,
        list: TabList {
            area: Rect { x: d.list_x, y: d.list_y, w: d.list_w, h: d.list_h },
            vertical: d.vertical,
            step: d.step,
            space_y: d.space_y,
            divider_y: d.divider_y,
            divider_h: d.divider_h,
            temp_y: d.temp_y,
        },
        x: d.x,
        y: d.y,
        at: d.at,
    }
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
