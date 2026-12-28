#[cfg(target_os = "macos")]
#[path = "mac/adblock.rs"]
mod adblock;
mod app_icon;
mod browser;
mod chrome;
mod clipboard;
mod cursor;
#[cfg(windows)]
mod curtain;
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
#[cfg(all(windows, feature = "cef"))]
mod gesture;
#[cfg_attr(target_os = "macos", path = "mac/extensions.rs")]
#[cfg_attr(all(windows, feature = "cef"), path = "cef/extensions.rs")]
mod extensions;
mod engine_fetch;
mod fetch;
mod log;
#[cfg_attr(target_os = "macos", path = "mac/lean.rs")]
#[cfg_attr(all(windows, feature = "cef"), path = "cef/lean.rs")]
mod lean;
#[cfg_attr(target_os = "macos", path = "mac/mem.rs")]
mod mem;
mod pages;
mod panes;
#[cfg_attr(target_os = "macos", path = "mac/platform.rs")]
mod platform;
mod settings_ipc;
#[cfg_attr(target_os = "macos", path = "mac/single.rs")]
mod single;
mod webview;

slint::include_modules!();

use lepton::layout::Layout;
use lepton::pack::{load_ui, pack_dir};
use lepton::drag::TabList;
use lepton::menus::TabState;
use lepton::split::Rect;
use lepton::tuning;
use lepton::store::{files, load_json, load_session, Settings};
use browser::{Browser, Options};
use events::{push, push_win, DlEv, Ev, WinId};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::collections::HashMap;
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

/// `%LOCALAPPDATA%\Lutra` (the web engine's profile), moved from the old name once.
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

    // %APPDATA%\Lutra; the first start after a rename moves the old folder (Lepton, AxNox Browser) here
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
    lepton::keys::set_keymap(ui_cfg.keymap.clone());
    PACK_WARNINGS.with(|w| *w.borrow_mut() = ui_cfg.warnings.clone());

    log::init(&data);
    let pack_layout = ui_cfg.layout_from_pack.then(|| ui_cfg.layout.clone());
    let mut notices: Vec<String> = settings_warn.into_iter().collect();
    if !ui_cfg.warnings.is_empty() {
        notices.push(format!("UI 팩 경고 {}개 — 설정에서 볼 수 있습니다. {}", ui_cfg.warnings.len(), ui_cfg.warnings[0]));
    }
    app_icon::select(&settings.app_icon);
    app_icon::use_shell(a.data_dir.is_none());
    if a.data_dir.is_none() {
        // shortcuts: the chosen icon (an update reinstalls them with the default one), and the
        // ones to an old name's exe moved here
        app_icon::apply_to_shell(app_icon::current());
    }

    #[cfg(all(windows, feature = "cef"))]
    webview::preload_extensions(&data);
    #[cfg(all(windows, feature = "cef"))]
    webview::preload_tracking(&settings.tracking);
    let engine = Rc::new(RefCell::new(webview::Engine::new(web_data)));
    let app = Rc::new(RefCell::new(App {
        windows: HashMap::new(),
        uis: HashMap::new(),
        active_normal: None,
        next_win: 1,
        engine,
        data: data.clone(),
        data_dir: a.data_dir.clone(),
        policy_scale: a.policy_scale,
        pack_layout,
        theme: ui_cfg.theme.clone(),
        settings: settings.clone(),
        started: std::time::Instant::now(),
    }));

    // links from other apps (the window exists, the event loop hasn't run yet)
    #[cfg(target_os = "macos")]
    default_browser::install_url_handler();

    App::open(&app, false, true, a.urls.clone(), notices)?;
    {
        let app2 = app.clone();
        events::set_handler(move |win, ev| match app2.try_borrow_mut() {
            Ok(mut a) => {
                a.dispatch(&app2, win, ev);
                Ok(())
            }
            Err(_) => Err((win, ev)),
        });
    }

    App::memory_later(&app, tuning::TICK);
    slint::run_event_loop()?;
    log::line("event loop ended");
    // a closed Lutra must really be gone soon: while this process lives it keeps the engine
    // profile, and a link opened from another app then starts a Lutra whose engine can't start
    #[cfg(windows)]
    exit_watchdog();
    let t = std::time::Instant::now();
    app.borrow_mut().shutdown_all();
    log::line(&format!("app shutdown {} ms", t.elapsed().as_millis()));
    #[cfg(all(windows, feature = "cef"))]
    webview::finish();
    log::line(&format!("engine stopped {} ms", t.elapsed().as_millis()));
    Ok(())
}

struct App {
    windows: HashMap<WinId, Browser>,
    uis: HashMap<WinId, MainWindow>,
    active_normal: Option<WinId>,
    next_win: WinId,
    engine: Rc<RefCell<webview::Engine>>,
    data: PathBuf,
    data_dir: Option<PathBuf>,
    policy_scale: u64,
    pack_layout: Option<Layout>,
    theme: lepton::theme::Theme,
    settings: Settings,
    #[cfg_attr(not(all(windows, feature = "cef")), allow(dead_code))]
    started: std::time::Instant,
}

impl App {
    /// The next look at how much memory Lutra uses.
    fn memory_later(app: &Rc<RefCell<App>>, after: std::time::Duration) {
        let after = match app.try_borrow() {
            Ok(a) => (after / a.policy_scale.clamp(1, 10) as u32).max(std::time::Duration::from_secs(1)),
            Err(_) => after,
        };
        slint::Timer::single_shot(after, || push(Ev::Memory));
    }

    /// Over the limit: closes the page of the tab unseen longest, in any window. Returns when
    /// to look again.
    fn memory_check(&mut self) -> std::time::Duration {
        let Some(m) = mem::measure() else { return tuning::TICK };
        #[cfg(all(windows, feature = "cef"))]
        if self.policy_scale > 1 || !platform::user_busy_here(tuning::GPU_USER_IDLE) {
            if self.windows.values().all(Browser::can_hold_picture) {
                webview::gpu::check(&m.children, self.started.elapsed().as_secs());
            }
        }
        let limit = self.latest_settings().memory_limit_mb as u64;
        if limit == 0 || m.total_mb <= limit {
            return tuning::TICK;
        }
        let Some((idle, win, tab)) = self.windows.iter().filter_map(|(&w, b)| b.idle_longest().map(|(s, t)| (s, w, t))).max() else {
            return tuning::TICK;
        };
        log::line(&format!("memory {} MB over {limit}: tab {tab} unseen for {idle} s", m.total_mb));
        if let Some(b) = self.windows.get_mut(&win) {
            b.discard_for_memory(tab);
        }
        #[cfg(all(windows, feature = "cef"))]
        webview::gpu::discarded();
        tuning::MEMORY_AGAIN
    }

    fn latest_settings(&self) -> Settings {
        self.active_normal
            .and_then(|id| self.windows.get(&id))
            .or_else(|| self.windows.values().find(|b| !b.private))
            .map(|b| b.settings.clone())
            .unwrap_or_else(|| self.settings.clone())
    }

    fn open(app: &Rc<RefCell<App>>, private: bool, primary: bool, urls: Vec<String>, notices: Vec<String>) -> Result<WinId, slint::PlatformError> {
        let (win, settings, pack_layout, theme, data, data_dir, policy_scale, engine) = {
            let mut a = app.borrow_mut();
            let win = a.next_win;
            a.next_win += 1;
            let settings = if primary { a.settings.clone() } else { a.latest_settings() };
            (win, settings, a.pack_layout.clone(), a.theme.clone(), a.data.clone(), a.data_dir.clone(), a.policy_scale, a.engine.clone())
        };

        let ui = MainWindow::new()?;
        chrome::apply_theme(&ui, &theme, settings.animations);
        chrome::apply_layout(&ui, &browser::window_layout(pack_layout.as_ref(), &settings), settings.compact, settings.tabs_top());
        if !notices.is_empty() {
            ui.set_notice(notices.join(" · ").into());
        }

        // Chrome → queue (tagged with this window's id)
        let br = ui.global::<Bridge>();
        frame::connect(&ui);
        br.set_app_name(lepton::APP_NAME.into());
        br.set_app_icon(app_icon::image());
        br.set_private_mode(private);
        br.set_engine_name(webview::ENGINE_NAME.into());
        br.set_version(env!("CARGO_PKG_VERSION").into());
        br.on_back(move || push_win(win, Ev::Back));
        br.on_forward(move || push_win(win, Ev::Forward));
        br.on_reload(move || push_win(win, Ev::Reload));
        br.on_stop(move || push_win(win, Ev::Stop));
        br.on_new_tab(move || push_win(win, Ev::NewTab));
        br.on_open_settings(move || push_win(win, Ev::Menu(lepton::menus::Cmd::Settings)));
        br.on_engine_action(move || push_win(win, Ev::EngineCmd(browser::engine::EngineCmd::Action)));
        br.on_engine_hide(move || push_win(win, Ev::EngineCmd(browser::engine::EngineCmd::Hide)));
        br.on_close_tab(move |id| push_win(win, Ev::CloseTab(id as u64)));
        br.on_activate_tab(move |id| push_win(win, Ev::ActivateTab(id as u64)));
        br.on_toggle_mute(move |id| push_win(win, Ev::ToggleMute(id as u64)));
        br.on_add_folder(move || push_win(win, Ev::AddFolder));
        br.on_toggle_folder(move |id| push_win(win, Ev::ToggleFolder(id as u64)));
        br.on_rename_folder(move |id, name| push_win(win, Ev::RenameFolder(id as u64, name.to_string())));
        br.on_remove_folder(move |id| push_win(win, Ev::RemoveFolder(id as u64)));
        br.on_close_group(move |id| push_win(win, Ev::CloseGroup(id as u64)));
        br.on_clear_temporary(move || push_win(win, Ev::ClearTemporary));
        br.on_tab_drag(move |d| push_win(win, Ev::TabDrag(tab_drag(d))));
        br.on_tab_drop(move |d| push_win(win, Ev::TabDrop(tab_drag(d))));
        br.on_held(|name, by| crate::log::line(&format!("autohide held: {name} by {by}")));
        br.on_tab_drag_cancel(move || push_win(win, Ev::TabDragCancel));
        br.on_edit_address(move || push_win(win, Ev::EditAddress));
        br.on_tab_menu_opening(move |saved, grouped, floating, muted, in_folder| {
            push_win(win, Ev::TabMenuOpening(TabState { saved, grouped, floating, muted, in_folder, dual: chrome::DUAL }));
        });
        br.on_tab_menu_pick(move |id, row| {
            push_win(win, Ev::TabMenuPick(id as u64, row.max(0) as usize));
        });
        br.on_page_menu_pick(move |row| push_win(win, Ev::PageMenuPick(row.max(0) as usize)));
        br.on_page_menu_key(move |k| push_win(win, Ev::PageMenuKey(k.to_string())));
        br.on_page_menu_closed(move || push_win(win, Ev::PageMenuClosed));
        br.on_find_changed(move |t| push_win(win, Ev::FindText(t.to_string())));
        br.on_find_step(move |forward| push_win(win, Ev::FindStep(forward)));
        br.on_find_closed(move || push_win(win, Ev::FindClosed));
        br.on_command(move |t, new| push_win(win, Ev::Command(t.to_string(), new)));
        br.on_typing(move |t| push_win(win, Ev::Typing(t.to_string())));
        br.on_address_focus(move |on| push_win(win, Ev::AddressFocus(on)));
        br.on_menu_pick(move |row| {
            push_win(win, Ev::MenuPick(row.max(0) as usize));
        });
        br.on_open_notices(move || push_win(win, Ev::OpenNotices));
        br.set_slides(cfg!(windows));
        br.on_hole(move |name, on, x, y, w, h| push_win(win, Ev::Hole(name.to_string(), on.then_some([x, y, w, h]))));
        br.on_side_resized(move |w, floating| push_win(win, Ev::SideResized(w, floating)));
        br.on_divider_moved(move |i, pos, done| push_win(win, Ev::Divider(i.max(0) as usize, pos, done)));
        br.on_dual(move |cmd| push_win(win, Ev::Dual(cmd)));
        br.on_download(move |cmd, id| push_win(win, Ev::DlCmd(cmd, id.max(0) as u64)));
        br.on_extension(move |row| push_win(win, Ev::ExtPick(row)));
        ui.on_content_changed(move || push_win(win, Ev::ContentChanged));
        ui.on_dismiss_notice(move || push_win(win, Ev::DismissNotice));

        ui.show()?;
        frame::shown(&ui);
        cursor::start(&ui, win);
        {
            use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};
            let w = ui.as_weak();
            ui.window().on_winit_window_event(move |_, ev| {
                if matches!(ev, WindowEvent::Focused(false)) {
                    push_win(win, Ev::ChromeBlur);
                }
                #[cfg(target_os = "macos")]
                if let WindowEvent::ModifiersChanged(m) = ev {
                    let s = m.state();
                    webview::set_mods(s.super_key(), s.control_key(), s.shift_key(), s.alt_key());
                }
                if matches!(ev, WindowEvent::Moved(_)) {
                    push_win(win, Ev::MainMoved);
                }
                if matches!(ev, WindowEvent::Resized(_)) {
                    if let Some(ui) = w.upgrade() {
                        let m = ui.window().is_maximized();
                        if ui.get_win_maximized() != m {
                            ui.set_win_maximized(m);
                        }
                    }
                }
                if let WindowEvent::KeyboardInput { event, .. } = ev {
                    if event.state.is_pressed() {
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
                            push_win(win, Ev::ChromeKey(s));
                            return EventResult::PreventDefault;
                        }
                    }
                }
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
                        push_win(win, Ev::Minimized(platform::is_minimized(h)));
                    }
                }
                EventResult::Propagate
            });
        }

        let b = Browser::new(
            &ui,
            engine,
            Options { win, private, primary, data: data.clone(), settings: settings.clone(), policy_scale, pack_layout, theme: theme.clone(), data_dir },
        );
        {
            let mut a = app.borrow_mut();
            a.windows.insert(win, b);
            a.uis.insert(win, ui.clone_strong());
            if !private {
                a.active_normal = Some(win);
            }
        }

        ui.window().on_close_requested(move || {
            log::line(&format!("window {win}: close requested"));
            push(Ev::CloseWindow(win));
            slint::CloseRequestResponse::KeepWindowShown
        });

        // The native window is reachable only once the event loop runs.
        {
            let app2 = app.clone();
            let w = ui.as_weak();
            let bg = theme.s1;
            let restore = settings.restore_session;
            let welcome = primary && !settings.welcome_done && urls.is_empty();
            let version = env!("CARGO_PKG_VERSION");
            let news = primary && urls.is_empty() && settings.news_due(version, pages::has_news(version));
            let news_mark = (welcome || news) && settings.news_seen != version;
            platform::when_window_ready(ui.as_weak(), move |h| {
                let Some(ui) = w.upgrade() else { return };
                platform::to_test_desktop(h, primary);
                platform::style_title_bar(h, (bg.0, bg.1, bg.2));
                if primary {
                    single::listen(&data, |urls, done| {
                        let _ = slint::invoke_from_event_loop(move || push(Ev::Remote(urls, Some(done))));
                    });
                    if engine_fetch::wanted() {
                        engine_fetch::start();
                    } else if cfg!(feature = "cef") {
                        std::thread::spawn(|| lepton::engine_pkg::cleanup_old(&lepton::engine_pkg::root(), &lepton::engine_pkg::builtin().version));
                    }
                }
                let mut a = app2.borrow_mut();
                let Some(bm) = a.windows.get_mut(&win) else { return };
                if primary {
                    let (mut session, warn) = load_session(&data.join(files::SESSION));
                    // the browser's own pages saved under an old name's address (a tab asleep keeps it)
                    session.tabs.iter_mut().for_each(|t| t.url = pages::to_display(&t.url));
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
                } else if urls.is_empty() {
                    bm.blank_tab();
                }
                for u in &urls {
                    bm.open_tab(u, false, true);
                }
                push_win(win, Ev::Flush);
            });
        }
        Ok(win)
    }

    fn dispatch(&mut self, app: &Rc<RefCell<App>>, win: Option<WinId>, ev: Ev) {
        match ev {
            Ev::OpenWindow { private } => {
                // Borrow of `self` is active here; schedule the open right after dispatch returns.
                let app2 = app.clone();
                slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                    if let Err(e) = App::open(&app2, private, false, vec![], vec![]) {
                        log::line(&format!("open window failed: {e}"));
                    }
                });
                return;
            }
            Ev::CloseWindow(w) => {
                self.close_window(w);
                return;
            }
            Ev::QuitAll => {
                if self.windows.values_mut().all(Browser::confirm_quit) {
                    self.shutdown_all();
                    let _ = slint::quit_event_loop();
                }
                return;
            }
            Ev::Memory => {
                let after = self.memory_check();
                let app2 = app.clone();
                slint::Timer::single_shot(std::time::Duration::ZERO, move || App::memory_later(&app2, after));
                return;
            }
            #[cfg(all(windows, feature = "cef"))]
            Ev::GpuRestart(pid) => {
                if self.windows.values_mut().map(Browser::hold_picture).filter(|ok| !ok).count() > 0 {
                    log::line("gpu: no picture to lay over a page");
                }
                // once the pictures are on screen
                slint::Timer::single_shot(tuning::COVER_OVERLAP, move || webview::gpu::end(pid));
                slint::Timer::single_shot(tuning::COVER_OVERLAP + tuning::GPU_PICTURE, || push(Ev::GpuRestarted));
                return;
            }
            #[cfg(all(windows, feature = "cef"))]
            Ev::GpuRestarted => {
                self.windows.values_mut().for_each(Browser::drop_picture);
                return;
            }
            Ev::Flush => {
                for b in self.windows.values_mut() {
                    b.handle(Ev::Flush);
                }
                return;
            }
            Ev::Engine(s) => {
                for b in self.windows.values_mut() {
                    b.handle(Ev::Engine(s.clone()));
                }
                return;
            }
            Ev::Ext(e) => {
                for b in self.windows.values_mut() {
                    b.handle(Ev::Ext(e.clone()));
                }
                return;
            }
            Ev::Remote(urls, done) => {
                // the last window is gone: this browser is closing, the other start takes over
                if done.is_some() && self.windows.is_empty() {
                    log::line("Remote: closing, not taken");
                    return;
                }
                if let Some(id) = self.active_normal.filter(|id| self.windows.contains_key(id)).or_else(|| self.windows.iter().find(|(_, b)| !b.private).map(|(&id, _)| id)) {
                    if let Some(b) = self.windows.get_mut(&id) {
                        b.handle(Ev::Remote(urls, None));
                    }
                    done.map(|d| d.send(()));
                } else {
                    let app2 = app.clone();
                    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                        let _ = App::open(&app2, false, false, urls, vec![]);
                        done.map(|d| d.send(()));
                    });
                }
                return;
            }
            _ => {}
        }

        if let Some(w) = win {
            if let Some(b) = self.windows.get_mut(&w) {
                if !b.private {
                    self.active_normal = Some(w);
                }
                b.handle(ev);
            }
            return;
        }

        // Untargeted events (from web pages, floats, downloads, page menu)
        let target = match &ev {
            Ev::Page(browser::extensions::POPUP, _) | Ev::Key(browser::extensions::POPUP, _) => {
                self.windows.iter().find(|(_, b)| b.has_ext_popup()).map(|(&id, _)| id)
            }
            Ev::Page(id, _) | Ev::Key(id, _) | Ev::FloatCmd(id, _) => {
                self.windows.iter().find(|(_, b)| b.owns_tab(*id)).map(|(&id, _)| id)
            }
            Ev::PageMenuPress(..) => {
                self.windows.iter().find(|(_, b)| b.has_page_menu()).map(|(&id, _)| id)
            }
            Ev::Dl(DlEv::Started { tab, .. }) => {
                self.windows.iter().find(|(_, b)| b.owns_tab(*tab)).map(|(&id, _)| id)
            }
            Ev::Dl(_) => {
                for b in self.windows.values_mut() {
                    b.handle(ev.clone());
                }
                return;
            }
            _ => None,
        };
        let target = target.or(self.active_normal).or_else(|| self.windows.keys().next().copied());
        if let Some(w) = target {
            if let Some(b) = self.windows.get_mut(&w) {
                b.handle(ev);
            }
        }
    }

    fn close_window(&mut self, w: WinId) {
        let Some(b) = self.windows.get_mut(&w) else { return };
        if !b.confirm_quit() {
            return;
        }
        let was_private = b.private;
        b.shutdown();
        b.hide_window();
        self.windows.remove(&w);
        self.uis.remove(&w);
        if self.active_normal == Some(w) {
            self.active_normal = self.windows.iter().find(|(_, b)| !b.private).map(|(&id, _)| id);
        }
        if was_private && !self.windows.values().any(|b| b.private) {
            self.engine.borrow_mut().drop_private_context();
        }
        if self.windows.is_empty() {
            let _ = slint::quit_event_loop();
        }
    }

    fn shutdown_all(&mut self) {
        for (_, mut b) in self.windows.drain() {
            b.shutdown();
            b.hide_window();
        }
        self.uis.clear();
        self.engine.borrow_mut().drop_private_context();
    }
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
