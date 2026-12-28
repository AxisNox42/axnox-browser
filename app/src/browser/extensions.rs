//! Extensions: getting one (Chrome Web Store or the user's file), asking, installing, and the
//! popups their toolbar buttons open.
use super::*;
use crate::events::{ExtEv, Staged};
use crate::{extensions as engine, fetch, ExtData};
use lepton::extensions::{self as core, List, Record};
use serde_json::{json, Value};
use std::path::Path;

/// The page id of the popup (never a tab's).
pub const POPUP: TabId = TabId::MAX - 1;
/// The popup's hole in the chrome (`main.slint`).
pub(super) const POPUP_HOLE: &str = "extpopup";
/// What `busy` says for the user's own file (others: the store's id).
const OWN_FILE: &str = "file";

#[derive(Default)]
pub(super) struct State {
    list: List,
    /// What is being fetched or added.
    busy: Option<String>,
    /// Unpacked, waiting for the user to agree.
    ask: Option<Staged>,
    /// Handed to the engine.
    adding: Option<Staged>,
    message: String,
    failed: bool,
    /// Newest version by id, once looked up.
    latest: HashMap<String, String>,
    looked: bool,
    popup: Option<Page>,
    opened: Option<Instant>,
    /// Pages that were open before an extension came: it does not work in them yet.
    stale: HashSet<TabId>,
    /// When that extension is ready.
    settled: Option<Instant>,
    /// Moved with the data folder (the rename): the engine loads them again from there.
    moved: Vec<String>,
}

impl State {
    pub(super) fn load(data: &Path) -> State {
        let (mut list, _): (List, _) = load_json(&data.join(files::EXTENSIONS));
        let moved = list.relocate(&data.join(files::EXTENSION_DIR));
        if !moved.is_empty() {
            let _ = save_json(&data.join(files::EXTENSIONS), &list);
        }
        State { list, moved, ..State::default() }
    }
}

/// `store`: the id and version it must be (None: the user's file).
fn unpack_file(file: &Path, root: &Path, store: Option<(&str, &str)>) -> Result<Staged, String> {
    let f = std::fs::File::open(file).map_err(|e| format!("파일을 열지 못했습니다: {e}"))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let dest = root.join(stamp.to_string());
    let go = || {
        let dir = core::unpack(f, &dest)?;
        let manifest = core::read_manifest(&dir)?;
        let Some((id, version)) = store else {
            core::pin_id(&dir, &manifest.name)?;
            return Ok(Staged { key: None, tag: String::new(), dir, manifest });
        };
        let f = std::fs::File::open(file).map_err(|e| e.to_string())?;
        let key = core::crx_key(std::io::BufReader::new(f), id).ok_or("웹 스토어의 파일이 그 확장 프로그램의 것이 아닙니다")?;
        core::pin_key(&dir, &key)?;
        Ok(Staged { key: Some(id.into()), tag: version.into(), dir, manifest })
    };
    let r = go();
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&dest);
    }
    r
}

/// What the store's newest file of `id` is. Blocks.
fn newest(id: &str, root: &Path) -> Result<core::Release, String> {
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    #[cfg(not(feature = "cef"))]
    let engine = wry::webview_version().unwrap_or_default();
    #[cfg(feature = "cef")]
    let engine = crate::webview::ENGINE_VERSION.to_string();
    let xml = fetch::text(&core::store_check(id, &engine), &root.join(format!("{id}.list")), tuning::EXT_LIST_MAX)?;
    core::read_check(&xml).ok_or_else(|| "웹 스토어에서 이 브라우저용 파일을 찾지 못했습니다".into())
}

/// Downloads it and unpacks it. Blocks.
fn fetch_newest(id: &str, root: &Path) -> Result<Staged, String> {
    let r = newest(id, root)?;
    let crx = root.join(format!("{id}.part"));
    let go = || {
        fetch::to_file(&r.url, &crx, tuning::EXT_ZIP_MAX)?;
        if core::file_sha256(&crx).ok().as_deref() != Some(&r.sha256) {
            return Err("받은 파일이 웹 스토어의 파일과 다릅니다. 설치하지 않았습니다".into());
        }
        unpack_file(&crx, root, Some((id, &r.version)))
    };
    let out = go();
    let _ = std::fs::remove_file(&crx);
    out
}

/// Runs `f` on another thread; its answer comes back as an event.
fn away(f: impl FnOnce() -> ExtEv + Send + 'static) {
    std::thread::spawn(move || {
        let ev = f();
        let _ = slint::invoke_from_event_loop(move || push(Ev::Ext(ev)));
    });
}

impl Browser {
    fn ext_root(&self) -> PathBuf {
        self.data.join(files::EXTENSION_DIR)
    }

    /// The first page exists: check the engine has what the list says.
    pub(super) fn ext_start(&self, p: &Page) {
        if engine::SUPPORTED && !self.ext.list.items.is_empty() {
            engine::list(&p.webview());
        }
    }

    pub(super) fn ext_event(&mut self, ev: ExtEv) {
        match ev {
            ExtEv::Listed(have) => {
                if let Some(p) = self.pages.values().next() {
                    for r in &self.ext.list.items {
                        match have.iter().find(|(id, _)| *id == r.id) {
                            // the engine still points at the old folder: same id, new place
                            Some(_) if self.ext.moved.contains(&r.id) => engine::add(&p.webview(), &r.dir),
                            Some((_, on)) if *on != r.on => engine::set_enabled(&p.webview(), &r.id, r.on),
                            Some(_) => {}
                            None if r.dir.is_dir() => engine::add(&p.webview(), &r.dir),
                            None => {}
                        }
                    }
                }
                self.ext.moved.clear();
                self.ext_sweep();
            }
            ExtEv::Staged(r) => {
                self.ext.busy = None;
                match r {
                    Ok(s) => {
                        self.ext_say("", false);
                        self.ext.ask = Some(s);
                    }
                    Err(e) => self.ext_say(e, true),
                }
            }
            ExtEv::Added(r) => self.ext_added(r),
            ExtEv::Removed => self.ext_sweep(),
            ExtEv::Settled => self.ext_reload_stale(),
            ExtEv::Latest(key, tag) => {
                self.ext.latest.insert(key, tag);
            }
        }
        self.ext_show();
    }

    fn ext_added(&mut self, r: Result<String, String>) {
        let Some(s) = self.ext.adding.take() else {
            // put back at start: keep it off if it was
            if let (Ok(id), Some(p)) = (&r, self.pages.values().next()) {
                if self.ext.list.get(id).is_some_and(|r| !r.on) {
                    engine::set_enabled(&p.webview(), id, false);
                }
            }
            return;
        };
        self.ext.busy = None;
        match r {
            Ok(id) => {
                let m = s.manifest;
                let how = if cfg!(feature = "cef") { "Lutra를 다시 시작하면 동작합니다" } else { "열려 있던 페이지는 다시 볼 때 새로 고쳐 적용합니다" };
                self.ext_say(format!("{} 추가됨 · {how}", m.name), false);
                self.ext.list.put(Record {
                    id,
                    key: s.key,
                    tag: s.tag,
                    name: m.name,
                    version: m.version,
                    dir: s.dir,
                    on: true,
                    popup: m.popup,
                    options: m.options,
                    icon: m.icon,
                });
                self.ext_save();
                self.ext_came();
            }
            Err(e) => self.ext_say(e, true),
        }
        self.ext_sweep();
    }

    /// An extension was added or turned on: pages already open load again when next seen.
    fn ext_came(&mut self) {
        let open = self.tabs.list().iter().filter(|t| !pages::is_internal(&t.url) && self.pages.contains_key(&t.id));
        self.ext.stale = open.map(|t| t.id).collect();
        self.ext.settled = Some(Instant::now() + tuning::EXT_SETTLE);
        slint::Timer::single_shot(tuning::EXT_SETTLE, || push(Ev::Ext(ExtEv::Settled)));
    }

    /// Loads the stale pages on screen again, except ones with unsaved typing.
    pub(super) fn ext_reload_stale(&mut self) {
        if self.ext.stale.is_empty() || self.ext.settled.is_some_and(|t| Instant::now() < t) {
            return;
        }
        for id in self.board.visible(self.tabs.active()) {
            let typing = self.tabs.get(id).is_some_and(|t| t.form_dirty || t.downloading);
            if !typing && self.ext.stale.remove(&id) {
                if let Some(p) = self.pages.get(&id) {
                    p.reload();
                }
            }
        }
    }

    fn ext_say(&mut self, text: impl Into<String>, failed: bool) {
        self.ext.message = text.into();
        self.ext.failed = failed;
    }

    fn ext_save(&mut self) {
        if let Err(e) = save_json(&self.data.join(files::EXTENSIONS), &self.ext.list) {
            self.ext_say(e, true);
        }
        self.ext_bar();
    }

    fn ext_idle(&self) -> bool {
        self.ext.busy.is_none() && self.ext.ask.is_none() && self.ext.adding.is_none()
    }

    /// Clears out folders nothing uses, when none is being worked on.
    fn ext_sweep(&self) {
        if self.ext_idle() {
            core::sweep(&self.ext_root(), &self.ext.list);
        }
    }

    // ---- the page (axnox://extensions) ----

    pub fn ext_ipc(&mut self, cmd: &str, msg: &Value) {
        let arg = |k: &str| msg.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let ready = engine::SUPPORTED && self.ext_idle();
        match cmd {
            "ext_get" => self.ext_look_up(),
            "ext_install" if ready => self.ext_fetch(arg("id")),
            "ext_store" => {
                self.open_tab(core::STORE, true, true);
            }
            "ext_file" if ready => {
                if let Some(f) = dl::pick_file(self.owner(), "확장 프로그램 파일 (.zip, .crx)", "*.zip;*.crx") {
                    self.ext.busy = Some(OWN_FILE.into());
                    self.ext_say("", false);
                    let root = self.ext_root();
                    away(move || ExtEv::Staged(unpack_file(Path::new(&f), &root, None)));
                }
            }
            "ext_agree" => {
                if let (Some(p), Some(s)) = (self.pages.values().next(), self.ext.ask.take()) {
                    self.ext.busy = Some(s.key.clone().unwrap_or_else(|| OWN_FILE.into()));
                    engine::add(&p.webview(), &s.dir);
                    self.ext.adding = Some(s);
                }
            }
            "ext_decline" => {
                self.ext.ask = None;
                self.ext_sweep();
            }
            "ext_on" => {
                let (id, on) = (arg("id"), msg.get("on").and_then(Value::as_bool).unwrap_or(true));
                if let Some(r) = self.ext.list.items.iter_mut().find(|r| r.id == id) {
                    r.on = on;
                    if let Some(p) = self.pages.values().next() {
                        engine::set_enabled(&p.webview(), &id, on);
                    }
                    self.ext_save();
                    if on {
                        self.ext_came();
                    }
                }
            }
            "ext_remove" => {
                let id = arg("id");
                // its own pages (options) go with it
                let home = format!("chrome-extension://{id}/");
                let gone: Vec<TabId> = self.tabs.list().iter().filter(|t| t.url.starts_with(&home)).map(|t| t.id).collect();
                for t in gone {
                    self.remove_tab(t);
                }
                if let (Some(_), Some(p)) = (self.ext.list.get(&id), self.pages.values().next()) {
                    engine::remove(&p.webview(), &id);
                    self.ext.list.remove(&id);
                    self.ext_say("삭제했습니다", false);
                    self.ext_save();
                }
            }
            "ext_options" => {
                let url = self.ext.list.get(&arg("id")).and_then(|r| r.options.as_ref().map(|o| r.url(o)));
                if let Some(u) = url {
                    self.open_tab(&u, true, true);
                }
            }
            "ext_home" => {
                let id = arg("id");
                if core::is_id(&id) {
                    self.open_tab(&core::store_page(&id), true, true);
                }
            }
            _ => {}
        }
        self.ext_show();
    }

    /// "추가" on a page of the store.
    pub(super) fn ext_from_store(&mut self, url: &str) {
        let Some(id) = core::store_id(url).map(String::from) else { return };
        if self.ext_idle() {
            self.ext_fetch(id);
        } else if self.ext.ask.is_none() {
            self.notice("다른 확장 프로그램을 추가하는 중입니다");
        }
        // asking, progress and the result are there
        self.open_internal(pages::EXTENSIONS);
        self.ext_show();
    }

    fn ext_fetch(&mut self, id: String) {
        if !core::is_id(&id) {
            return;
        }
        self.ext_say("웹 스토어에서 받는 중…", false);
        self.ext.busy = Some(id.clone());
        let root = self.ext_root();
        away(move || ExtEv::Staged(fetch_newest(&id, &root)));
    }

    /// Once per run, when the page is first opened: is there a newer version of what is installed?
    fn ext_look_up(&mut self) {
        if std::mem::replace(&mut self.ext.looked, true) {
            return;
        }
        for id in self.ext.list.items.iter().filter_map(|r| r.key.clone()).filter(|k| core::is_id(k)) {
            let root = self.ext_root();
            away(move || {
                let v = newest(&id, &root).map(|r| r.version).unwrap_or_default();
                ExtEv::Latest(id, v)
            });
        }
    }

    /// Puts the state on every open extensions page.
    fn ext_show(&self) {
        let tabs = self.tabs.list().iter().filter(|t| t.url == pages::EXTENSIONS);
        let to: Vec<&Page> = tabs.filter_map(|t| self.pages.get(&t.id)).collect();
        if to.is_empty() {
            return;
        }
        let icon = |r: &Record| r.icon_png().map(|b| format!("data:image/png;base64,{}", core::base64(&b)));
        let newer = |r: &Record| {
            let l = r.key.as_ref().and_then(|k| self.ext.latest.get(k));
            l.is_some_and(|l| !l.is_empty() && *l != r.tag)
        };
        let installed = self.ext.list.items.iter().map(|r| {
            json!({
                "id": r.id, "store": r.key.as_deref().is_some_and(core::is_id), "name": r.name, "version": r.version, "on": r.on,
                "options": r.options.is_some(), "icon": icon(r), "newer": newer(r),
            })
        });
        let offers = core::CATALOG
            .iter()
            .filter(|e| self.ext.list.get(e.id).is_none())
            .map(|e| json!({ "id": e.id, "name": e.name, "about": e.about }));
        let ask = self.ext.ask.as_ref().map(|s| {
            json!({ "name": s.manifest.name, "version": s.manifest.version, "can": s.manifest.can, "store": s.key.is_some() })
        });
        let data = json!({
            "supported": engine::SUPPORTED,
            "installed": installed.collect::<Vec<_>>(),
            "offers": offers.collect::<Vec<_>>(),
            "ask": ask,
            "busy": self.ext.busy,
            "message": self.ext.message,
            "failed": self.ext.failed,
        });
        for p in to {
            p.eval(&format!("window.axnoxExt && window.axnoxExt({data})"));
        }
    }

    // ---- toolbar ----

    /// The list behind the toolbar button.
    pub(super) fn ext_bar(&self) {
        let Some(ui) = self.ui() else { return };
        let row = |r: &Record| {
            let icon = r.icon_png().and_then(|b| chrome::decode_icon(&b));
            ExtData { name: r.name.as_str().into(), has_icon: icon.is_some(), icon: icon.unwrap_or_default() }
        };
        let rows: Vec<ExtData> = self.ext.list.on().map(row).collect();
        let br = ui.global::<Bridge>();
        if let Some(fresh) = chrome::set_rows(br.get_extensions(), rows) {
            br.set_extensions(fresh);
        }
    }

    /// A row of that list (-1: the page to manage them).
    pub(super) fn ext_pick(&mut self, row: i32) {
        let Some(ui) = self.ui() else { return };
        ui.global::<Overlay>().set_ext_open(false);
        if row < 0 {
            return self.open_internal(pages::EXTENSIONS);
        }
        let Some(r) = self.ext.list.on().nth(row as usize).cloned() else { return };
        match (&r.popup, &r.options) {
            (Some(p), _) => self.ext_popup(&r.url(p)),
            (None, Some(o)) => {
                self.open_tab(&r.url(o), true, true);
            }
            (None, None) => self.notice(format!("{} — 누를 것 없이 알아서 동작하는 확장 프로그램입니다", r.name)),
        }
    }

    fn ext_popup(&mut self, url: &str) {
        let Some(ui) = self.ui() else { return };
        let Some(hwnd) = platform::main_hwnd(ui.window()) else { return };
        self.ext.popup = None;
        let tab = self.tabs.active().and_then(|a| self.tabs.get(a)).map(|t| pages::to_load(&t.url)).unwrap_or_default();
        let created = Page::create_popup(&mut self.engine.borrow_mut(), &platform::Parent(hwnd), POPUP, url, &tab);
        match created {
            Ok(p) => {
                crate::webview::profile::set_color_scheme(&p.webview(), &self.settings.page_theme);
                self.ext.popup = Some(p);
                self.ext.opened = Some(Instant::now());
                let ov = ui.global::<Overlay>();
                ov.set_ext_w(tuning::EXT_POPUP.0);
                ov.set_ext_h(tuning::EXT_POPUP.1);
                ov.set_ext_popup_open(true);
                self.mark(|s| s.layout = true);
            }
            Err(e) => self.notice(e),
        }
    }

    /// The popup just opened (the page under it may still report focus).
    pub(super) fn ext_just_opened(&self) -> bool {
        self.ext.opened.is_some_and(|t| t.elapsed() < tuning::PANEL_GRACE)
    }

    pub(super) fn ext_popup_closed(&mut self) {
        // a new one opened in the same breath stays
        let open = self.ui().is_some_and(|ui| ui.global::<Overlay>().get_ext_popup_open());
        if !open && self.ext.popup.take().is_some() {
            if let Some(p) = self.active_page() {
                p.focus();
            }
        }
    }

    pub(super) fn ext_close_popup(&self) {
        if let Some(ui) = self.ui() {
            ui.global::<Overlay>().set_ext_popup_open(false);
        }
    }

    /// Puts the popup's page inside its frame.
    pub(super) fn ext_place(&mut self) {
        let Some(&[x, y, w, h]) = self.holes.get(POPUP_HOLE) else { return };
        let Some(ui) = self.ui() else { return };
        let s = ui.window().scale_factor();
        let radius = (ui.get_card_radius() * s).round() as i32;
        if let Some(p) = &mut self.ext.popup {
            // inside the frame's 1 px border
            let px = |v: f32| (v * s).round() as i32;
            p.set_bounds(px(x + 1.0), px(y + 1.0), px(w - 2.0), px(h - 2.0), radius);
        }
    }

    pub(super) fn ext_popup_event(&mut self, pe: PageEv) {
        match pe {
            PageEv::ExtPopup(m) => {
                if m == "esc" {
                    return self.ext_close_popup();
                }
                let size = m.strip_prefix("size:").and_then(|s| s.split_once(','));
                let Some((Ok(w), Ok(h))) = size.map(|(w, h)| (w.parse::<u16>(), h.parse::<u16>())) else { return };
                if let Some(ui) = self.ui() {
                    let ov = ui.global::<Overlay>();
                    ov.set_ext_w(f32::from(w).clamp(tuning::EXT_POPUP_MIN, tuning::EXT_POPUP_MAX.0));
                    ov.set_ext_h(f32::from(h).clamp(tuning::EXT_POPUP_MIN, tuning::EXT_POPUP_MAX.1));
                }
            }
            PageEv::Loading(false) => {
                self.ext_place();
                if let Some(p) = &self.ext.popup {
                    p.show(true);
                    p.focus();
                }
            }
            PageEv::NewWindow(url, popup) => {
                self.ext_close_popup();
                let from = self.tabs.active().unwrap_or(POPUP);
                self.open_popup(from, &url, popup.as_deref());
            }
            PageEv::OpenLink(url, front) => {
                if front {
                    self.ext_close_popup();
                }
                self.open_tab(&url, true, front);
            }
            PageEv::CloseWindow => self.ext_close_popup(),
            _ => {}
        }
    }

    pub(super) fn ext_popup_page(&self) -> Option<&Page> {
        self.ext.popup.as_ref()
    }

    pub(super) fn ext_shutdown(&mut self) {
        self.ext.popup = None;
    }
}
