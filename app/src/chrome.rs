//! Puts the UI pack (layout + theme) and the tab list onto the Slint window.
use crate::{BarData, BarKind, Bridge, DlLook, DownloadData, MainWindow, MenuData, Metrics, PartKind, RowData, SuggestData, TabData, TabLook, Theme};
use lepton::history::Suggestion;
use lepton::layout::{rows, Bar, BarMode, Edge, Item, Layout, SIDE_MAX, SIDE_MIN};
use lepton::menus::{main_menu, Entry, SiteOff};
use lepton::tabs::{Tab, TabState};
use lepton::theme::{Rgb, Theme as ThemeCfg};
use lepton::tuning::GROUP_ICONS;
use slint::{Color, ComponentHandle, ModelRc, SharedString, VecModel};
use std::rc::Rc;

fn color(c: Rgb) -> Color {
    Color::from_rgb_u8(c.0, c.1, c.2)
}

/// None: nothing to draw (`panels`, which old packs may still list).
fn part(i: Item) -> Option<PartKind> {
    Some(match i {
        Item::Tabs => PartKind::Tabs,
        Item::Address => PartKind::Address,
        Item::Back => PartKind::Back,
        Item::Forward => PartKind::Forward,
        Item::Reload => PartKind::Reload,
        Item::NewTab => PartKind::NewTab,
        Item::Panels => return None,
        Item::Spacer => PartKind::Spacer,
        Item::Menu => PartKind::Menu,
        Item::Downloads => PartKind::Downloads,
        Item::Extensions => PartKind::Extensions,
        Item::Settings => PartKind::Settings,
    })
}

fn bar_data(b: &Bar, vertical: bool) -> BarData {
    let rows: Vec<RowData> = rows(&b.items, vertical)
        .iter()
        .map(|r| RowData {
            items: ModelRc::new(VecModel::from(r.items.iter().filter_map(|&i| part(i)).collect::<Vec<_>>())),
            tabs_plus: r.tabs_plus,
            stretch: r.stretches(),
        })
        .collect();
    BarData {
        size: b.size as f32,
        mode: match b.mode {
            BarMode::Fixed => BarKind::Fixed,
            BarMode::Collapsed => BarKind::Collapsed,
            BarMode::AutoHide => BarKind::AutoHide,
        },
        rows: ModelRc::new(VecModel::from(rows)),
        resizable: vertical && b.items.contains(&Item::Tabs),
    }
}

/// Bars that take layout space, in screen order (outer first for top/left; the model
/// for bottom/right is reversed so the outer bar is drawn last, at the edge).
fn fixed_bars(l: &Layout, e: Edge) -> ModelRc<BarData> {
    let mut v: Vec<BarData> = l.bars(e).iter().filter(|b| b.mode != BarMode::AutoHide).map(|b| bar_data(b, e.vertical())).collect();
    if matches!(e, Edge::Bottom | Edge::Right) {
        v.reverse();
    }
    ModelRc::new(VecModel::from(v))
}

/// All auto-hide bars of an edge merged into one (largest size, items in order).
fn auto_bar(l: &Layout, e: Edge) -> Option<BarData> {
    let autos: Vec<&Bar> = l.bars(e).iter().filter(|b| b.mode == BarMode::AutoHide).collect();
    if autos.is_empty() {
        return None;
    }
    let merged = Bar {
        size: autos.iter().map(|b| b.size).max().unwrap_or(40),
        mode: BarMode::AutoHide,
        items: autos.iter().flat_map(|b| b.items.iter().copied()).collect(),
    };
    Some(bar_data(&merged, e.vertical()))
}

pub fn apply_theme(ui: &MainWindow, t: &ThemeCfg, animations: bool) {
    let th = ui.global::<Theme>();
    th.set_bg(color(t.bg));
    th.set_s1(color(t.s1));
    th.set_s2(color(t.s2));
    th.set_s3(color(t.s3));
    th.set_border(color(t.border));
    th.set_text(color(t.text));
    th.set_text2(color(t.text2));
    th.set_text3(color(t.text3));
    th.set_brand(color(t.brand));
    th.set_on_brand(color(t.on_brand));
    th.set_danger(color(t.danger));
    th.set_focus(color(t.focus));
    th.set_radius(t.radius as f32);
    th.set_font(t.font.as_str().into());
    th.set_density(t.density);
    th.set_font_size(t.font_size as f32);
    set_animations(ui, t, animations);
    let m = ui.global::<Metrics>();
    m.set_tab_h(t.tab_height as f32);
    m.set_gap(t.gap as f32);
    m.set_side_min(SIDE_MIN as f32);
    m.set_side_max(SIDE_MAX as f32);
}

pub fn set_animations(ui: &MainWindow, t: &ThemeCfg, on: bool) {
    ui.global::<Theme>().set_anim(if on { t.animation_ms as i64 } else { 0 });
}

pub fn menu_model<C>(m: &[Entry<C>]) -> ModelRc<MenuData> {
    let rows: Vec<MenuData> = m.iter().map(|e| MenuData { label: e.label.as_str().into(), keys: e.keys.as_str().into(), gap: e.gap, off: false, checked: false }).collect();
    ModelRc::new(VecModel::from(rows))
}

/// Is this the Mac version (shortcut names)?
pub const MAC: bool = cfg!(target_os = "macos");
/// Are there mouse gestures (they need the engine's own windows)?
pub const GESTURES: bool = cfg!(all(windows, feature = "cef"));
/// The main menu before the website is known.
pub const NO_SITE: SiteOff = SiteOff { gestures: if GESTURES { Some(false) } else { None }, dark: None };
/// Is there dual tab (it needs the engine to hold back a page change)?
pub const DUAL: bool = GESTURES;

pub fn set_main_menu(ui: &MainWindow, compact: bool, tabs_top: bool, site: SiteOff) {
    let br = ui.global::<Bridge>();
    let menu = main_menu(compact, tabs_top, site, MAC);
    br.set_menu_gaps(menu.iter().filter(|e| e.gap).count() as i32);
    br.set_menu_rows(menu_model(&menu));
}

/// Puts the bars of `l` on the window, and the main menu that goes with them (gestures on: the
/// next draw knows the website). `tabs_top`: which preset is in use.
pub fn apply_layout(ui: &MainWindow, l: &Layout, compact: bool, tabs_top: bool) {
    set_main_menu(ui, compact, tabs_top, NO_SITE);
    ui.set_top_bars(fixed_bars(l, Edge::Top));
    ui.set_bottom_bars(fixed_bars(l, Edge::Bottom));
    ui.set_left_bars(fixed_bars(l, Edge::Left));
    ui.set_right_bars(fixed_bars(l, Edge::Right));
    let set = |e: Edge, on: &dyn Fn(bool), data: &dyn Fn(BarData)| match auto_bar(l, e) {
        Some(b) => {
            data(b);
            on(true)
        }
        None => on(false),
    };
    set(Edge::Top, &|v| ui.set_auto_top_on(v), &|b| ui.set_auto_top(b));
    set(Edge::Bottom, &|v| ui.set_auto_bottom_on(v), &|b| ui.set_auto_bottom(b));
    set(Edge::Left, &|v| ui.set_auto_left_on(v), &|b| ui.set_auto_left(b));
    set(Edge::Right, &|v| ui.set_auto_right_on(v), &|b| ui.set_auto_right(b));
}

/// The short badge text for a tab: first letter of the site name. An address without a
/// name (an IP such as 127.0.0.1, or none) gives the title's first letter instead, so a row
/// of local pages does not read as a column of "1"s.
pub fn badge(url: &str, title: &str) -> String {
    let host = url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let bare = host.trim_matches(|c| c == '[' || c == ']');
    let from = if host.is_empty() || bare.parse::<std::net::IpAddr>().is_ok() { title } else { host };
    from.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default()
}

/// The host a favicon is cached under ("www." dropped, so both forms share one icon).
pub fn icon_key(url: &str) -> String {
    let host = url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(&host).to_string()
}

/// A host usable as a favicon file name (letters, digits, '-', '.'; no "..").
pub fn icon_file_ok(key: &str) -> bool {
    !key.is_empty() && key.len() <= 253 && !key.contains("..") && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

/// The app icon, for the browser's own pages.
pub fn app_icon() -> Option<slint::Image> {
    Some(crate::app_icon::image())
}

/// Decodes a favicon PNG into an image (None when it is not a readable PNG).
pub fn decode_icon(png_bytes: &[u8]) -> Option<slint::Image> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(png_bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width, info.height);
    if w == 0 || h == 0 || w > 512 || h > 512 {
        return None;
    }
    let data = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::GrayscaleAlpha => data.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Rgb => data.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        _ => return None,
    };
    let px = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&rgba, w, h);
    Some(slint::Image::from_rgba8(px))
}

/// One row per entry of `rows` (a split group's tabs share a row in the side list; the top
/// strip passes one tab per row). `main(row)` is the tab whose title and id the row shows.
pub fn tab_rows(
    tabs: &[Tab],
    rows: &[Vec<u64>],
    main: &dyn Fn(&[u64]) -> u64,
    loading: &dyn Fn(u64) -> bool,
    icon: &dyn Fn(&str) -> Option<slint::Image>,
    grouped: &dyn Fn(u64) -> bool,
    floating: &dyn Fn(u64) -> bool,
) -> Vec<TabData> {
    let get = |id: u64| tabs.iter().find(|t| t.id == id);
    rows.iter()
        .filter_map(|row| {
            let t = get(main(row))?;
            let icons: Vec<slint::Image> = if row.len() > 1 {
                row.iter().filter_map(|&m| get(m)).map(|m| icon(&m.url).unwrap_or_default()).take(GROUP_ICONS).collect()
            } else {
                vec![]
            };
            let own = icon(&t.url);
            Some(TabData {
                id: t.id as i32,
                title: SharedString::from(if !t.title.is_empty() {
                    t.title.as_str()
                } else if crate::pages::is_newtab(&t.url) {
                    "새 탭"
                } else {
                    t.url.as_str()
                }),
                host: badge(&t.url, &t.title).into(),
                pinned: t.pinned,
                state: match t.state {
                    TabState::Live => TabLook::Live,
                    TabState::Frozen => TabLook::Frozen,
                    TabState::Discarded => TabLook::Asleep,
                },
                audible: row.iter().filter_map(|&m| get(m)).any(|m| m.audible),
                muted: t.muted,
                loading: loading(t.id),
                has_icon: own.is_some(),
                icon: own.unwrap_or_default(),
                grouped: grouped(t.id),
                members: row.len() as i32,
                icons: ModelRc::new(VecModel::from(icons)),
                floating: floating(t.id),
                is_folder: false,
                folder_open: false,
                in_folder: t.pinned && t.folder.is_some(),
            })
        })
        .collect()
}

pub fn folder_row(id: u64, name: &str, open: bool) -> TabData {
    TabData {
        id: id as i32,
        title: name.into(),
        host: "".into(),
        pinned: true,
        state: TabLook::Live,
        audible: false,
        muted: false,
        loading: false,
        icon: Default::default(),
        has_icon: false,
        grouped: false,
        members: 1,
        icons: ModelRc::new(VecModel::from(Vec::new())),
        floating: false,
        is_folder: true,
        folder_open: open,
        in_folder: false,
    }
}

/// Puts `rows` into a list the window already shows, changing only rows that differ. A new
/// model would rebuild every item, which drops a press in progress (dragging a tab).
pub fn set_rows<T: Clone + PartialEq + 'static>(current: ModelRc<T>, rows: Vec<T>) -> Option<ModelRc<T>> {
    use slint::Model;
    let Some(m) = current.as_any().downcast_ref::<VecModel<T>>() else {
        return Some(ModelRc::new(Rc::new(VecModel::from(rows))));
    };
    let n = rows.len();
    for (i, r) in rows.into_iter().enumerate() {
        if i < m.row_count() {
            if m.row_data(i).as_ref() != Some(&r) {
                m.set_row_data(i, r);
            }
        } else {
            m.push(r);
        }
    }
    while m.row_count() > n {
        m.remove(m.row_count() - 1);
    }
    None
}

pub fn suggest_model(s: &[Suggestion], icon: &dyn Fn(&str) -> Option<slint::Image>) -> ModelRc<SuggestData> {
    ModelRc::new(VecModel::from(
        s.iter()
            .map(|x| {
                let i = icon(&x.url);
                SuggestData {
                    url: x.url.as_str().into(),
                    title: x.title.as_str().into(),
                    host: badge(&x.url, &x.title).into(),
                    has_icon: i.is_some(),
                    icon: i.unwrap_or_default(),
                    hint: "".into(),
                    action: "".into(),
                }
            })
            .collect::<Vec<_>>(),
    ))
}

pub fn palette_model(items: &[lepton::palette::Item], icon: &dyn Fn(&str) -> Option<slint::Image>) -> ModelRc<SuggestData> {
    ModelRc::new(VecModel::from(
        items
            .iter()
            .map(|x| {
                let i = if x.icon_url.is_empty() { None } else { icon(&x.icon_url) };
                let host = if !x.badge.is_empty() { x.badge.clone() } else { badge(&x.icon_url, &x.title) };
                SuggestData {
                    url: x.subtitle.as_str().into(),
                    title: x.title.as_str().into(),
                    host: host.into(),
                    has_icon: i.is_some(),
                    icon: i.unwrap_or_default(),
                    hint: x.hint.as_str().into(),
                    action: x.action.as_str().into(),
                }
            })
            .collect::<Vec<_>>(),
    ))
}

/// The downloads panel rows. `speed` gives bytes/s of a running download, `missing` tells
/// which finished files are gone.
pub fn download_rows(
    list: &lepton::downloads::List,
    speed: &dyn Fn(u64) -> Option<f64>,
    missing: &dyn Fn(u64) -> bool,
) -> Vec<DownloadData> {
    use lepton::downloads::State;
    list.items
        .iter()
        .map(|r| {
            let gone = r.state == State::Done && missing(r.id);
            DownloadData {
                id: r.id as i32,
                name: r.name().into(),
                badge: r.badge().into(),
                status: r.status(speed(r.id), !gone).into(),
                progress: if r.state.active() { r.fraction().unwrap_or(-1.0) } else { 1.0 },
                state: match r.state {
                    State::Running => DlLook::Running,
                    State::Paused => DlLook::Paused,
                    State::Done if gone => DlLook::Missing,
                    State::Done => DlLook::Done,
                    State::Cancelled | State::Failed => DlLook::Failed,
                },
            }
        })
        .collect()
}
