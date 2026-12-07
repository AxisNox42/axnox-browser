# AxNox Browser 0.1.0 (Windows) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 화면은 Slint로 직접 그리고 탭은 WebView2로 띄우는, 가만히 있을 때 CPU ≈ 0인 Windows 브라우저 0.1.0. 레이아웃·테마는 UI 팩 파일로 바꿀 수 있다.

**Architecture:** OS와 무관한 코어 라이브러리(`src/`: 레이아웃·테마·팩·주소 해석·탭 상태 기계·기록·세션/설정)와, 이를 쓰는 앱 크레이트(`app/`: Slint 창, `wry` 자식 웹뷰, Windows 전용 가벼움 모듈)로 나눈다. 앱은 코어 상태를 화면·웹뷰에 반영하는 얇은 층이다.

**Tech Stack:** Rust(stable), Slint 1.x(`renderer-software`, `backend-winit`), `wry`(최신 0.x) + `webview2-com`(wry가 쓰는 버전), `windows` crate, `rusqlite`(`bundled`), `serde`/`serde_json`, `url`, `cargo-packager`(NSIS).

**Spec:** `Axnox_Browser/docs/Plans/2026-12-07_axnox-browser_spec.md`

## Global Constraints
- Windows만(0.1.0). 다른 OS 코드는 만들지 않되 코어(`src/`)에는 OS 의존 코드 금지.
- 화면: 타이머·폴링·무한 애니메이션 금지. 애니메이션 ≤150ms, 설정 `animations=false`면 0.
- 보안 기능(SmartScreen 등)을 끄는 엔진 플래그 금지.
- 팩 폴더 `%APPDATA%\AxNox\ui\browser\`, `.disabled` 파일 또는 `AXNOX_UI_SAFE` 환경 변수가 있으면 팩 무시.
- 설정·세션 `%APPDATA%\AxNox Browser\`, 웹뷰 데이터 `%LOCALAPPDATA%\AxNox Browser\WebView2\`.
- 기본값: 검색 Google, 얼리기 5분, 내리기 30분, 광고 차단 켬.
- 테마 기본값 = 루트 `README.md` §2 v2 토큰(`bg #121315`, `s1 #1a1b1e`, `s2 #222428`, `s3 #2c2e33`, `border #383a40`, `text #f1f1f3`, `text-2 #b9bbc2`, `text-3 #90939b`, `danger #ff7a6b`, `focus #ffd28a`).
- `unwrap()`/`expect()` 대신 `Result`, 사용자에게 보이는 오류는 한국어.
- 실앱 실행·벤치는 패키지 밖(WMI, CLAUDE.md §3.1). 결과는 `D:\` 경로에.
- Cargo: `[profile.dev] debug = "line-tables-only"`, `[profile.dev.package."*"] debug = false`.

## Review Focus
1. 망가진·일부만 쓴 팩 파일 → 앱은 내장값으로 뜨고 경고 목록에 이유가 남는다 (Task 2·4 테스트).
2. `tabs` 부품이 없는 레이아웃 → 탭에 접근할 길이 사라지면 안 됨: 위 막대 맨 앞에 `tabs`를 넣고 경고 (Task 2 테스트).
3. 소리 나는 탭·고정 탭·입력 중인 폼이 있는 탭 → 절대 얼리거나 내리지 않음 (Task 6 테스트).
4. 세션·설정 파일이 깨졌거나 새 버전 형식 → 빈 세션/기본 설정으로 시작, 원본은 `.bad` 백업 (Task 8 테스트).
5. Windows 배율 125·150%·모니터 간 이동 → 웹뷰가 본문 영역에 정확히 맞음(논리 ↔ 물리 픽셀) (Task 10 확인 단계).

---

### Task 1: 프로젝트 뼈대 + ADR + README 예외

**Files:**
- Create: `Axnox_Browser/Cargo.toml`(workspace + 코어 패키지 `axnox_browser`), `src/lib.rs`, `app/Cargo.toml`(패키지 `axnox-browser`, bin), `app/src/main.rs`, `app/build.rs`(slint-build), `app/ui/main.slint`, `.gitignore`(`target/`), `README.md`, `docs/{Plans,Smoke,ADR,Releases,Bench}/.gitkeep`, `docs/ADR/001_native-chrome-system-webview.md`
- Modify: 루트 `README.md` 기술 스택 예외 목록(Wallpaper 아래에 Browser: Rust + Slint software + wry/WebView2, 이유 한 줄), `Skills.md` §2 "예외는 README" 문장은 그대로.

- [ ] **Step 1:** `git init`, 위 파일 생성. ADR 001에 spec의 "접근 방식" 표와 폴더 구조(`src/` 코어, `app/` 앱 — Tauri 트리 대신)를 옮긴다.
- [ ] **Step 2:** `app/ui/main.slint`에 빈 `MainWindow`(1200×800, 제목 "AxNox Browser"), `main.rs`는 창을 띄우기만.
- [ ] **Step 3:** Run `cargo build` (워크스페이스 루트) → 경고 없이 성공.
- [ ] **Step 4:** Commit `chore: scaffold AxNox Browser workspace and ADR 001`

### Task 2: 코어 레이아웃 (`layout.json`)

**Files:** Create `src/layout.rs`; Test `tests/layout.rs`

**Interfaces — Produces:**
```rust
pub enum Edge { Top, Bottom, Left, Right }
pub enum BarMode { Fixed, Collapsed, AutoHide }          // json: "fixed"|"collapsed"|"autohide"
pub enum Item { Tabs, Address, Back, Forward, Reload, NewTab, Panels, Spacer, Menu }  // json: 소문자
pub struct Bar { pub size: u32, pub mode: BarMode, pub items: Vec<Item> }
pub struct Layout { pub top: Option<Bar>, pub bottom: Option<Bar>, pub left: Option<Bar>, pub right: Option<Bar> }
impl Layout { pub fn default_layout() -> Layout; pub fn bar(&self, e: Edge) -> Option<&Bar>; }
pub fn parse_layout(json: &str) -> (Layout, Vec<String>)   // (결과, 한국어 경고)
```
기본 레이아웃: `top { size 40, fixed, [back, forward, reload, tabs, newtab, address, menu] }`, 나머지 없음.

- [ ] **Step 1: 실패하는 테스트**
```rust
#[test] fn empty_is_default() { let (l, w) = parse_layout("{}"); assert_eq!(l, Layout::default_layout()); assert!(w.is_empty()); }
#[test] fn spec_example_parses() {
    let (l, w) = parse_layout(r#"{"version":1,"top":{"size":40,"items":["back","forward","reload","address","menu"]},"left":{"size":240,"mode":"autohide","items":["tabs","spacer","panels"]}}"#);
    assert!(w.is_empty()); let left = l.bar(Edge::Left).unwrap();
    assert_eq!(left.mode, BarMode::AutoHide); assert_eq!(left.items[0], Item::Tabs); assert_eq!(left.size, 240); }
#[test] fn unknown_item_dropped_with_warning() { let (l, w) = parse_layout(r#"{"top":{"size":40,"items":["tabs","rocket"]}}"#); assert_eq!(l.bar(Edge::Top).unwrap().items, vec![Item::Tabs]); assert_eq!(w.len(), 1); }
#[test] fn duplicate_tabs_keeps_first() { let (l, _) = parse_layout(r#"{"top":{"size":40,"items":["tabs"]},"left":{"size":200,"items":["tabs"]}}"#); assert!(l.bar(Edge::Left).unwrap().items.is_empty()); }
#[test] fn missing_tabs_inserted_top_front() { let (l, w) = parse_layout(r#"{"top":{"size":40,"items":["address"]}}"#); assert_eq!(l.bar(Edge::Top).unwrap().items[0], Item::Tabs); assert!(!w.is_empty()); }
#[test] fn missing_tabs_no_top_creates_top() { let (l, _) = parse_layout(r#"{"left":{"size":200,"items":["address"]}}"#); assert_eq!(l.bar(Edge::Top).unwrap().items, vec![Item::Tabs]); }
#[test] fn size_clamped() { let (l, w) = parse_layout(r#"{"top":{"size":5000,"items":["tabs"]}}"#); assert_eq!(l.bar(Edge::Top).unwrap().size, 600); assert_eq!(w.len(), 1); }
#[test] fn bad_json_is_default_with_warning() { let (l, w) = parse_layout("{oops"); assert_eq!(l, Layout::default_layout()); assert_eq!(w.len(), 1); }
#[test] fn newer_version_still_reads_known_fields() { let (_, w) = parse_layout(r#"{"version":9,"top":{"size":40,"items":["tabs"]}}"#); assert!(w.iter().any(|s| s.contains("버전"))); }
```
- [ ] **Step 2:** Run `cargo test --test layout` → FAIL(없는 모듈).
- [ ] **Step 3:** 구현. 크기 범위 막대 `24..=600`. `serde_json::Value`로 받아 필드별로 검사(한 필드 오류가 전체를 버리지 않게). 탭 보정 규칙은 위 테스트 그대로.
- [ ] **Step 4:** Run `cargo test --test layout` → PASS.
- [ ] **Step 5:** Commit `feat(core): layout.json parsing with safe fallbacks`

### Task 3: 코어 테마 (`theme.json`)

**Files:** Create `src/theme.rs`; Test `tests/theme.rs`

**Interfaces — Produces:**
```rust
pub struct Rgb(pub u8, pub u8, pub u8);
pub struct Theme { pub bg: Rgb, pub s1: Rgb, pub s2: Rgb, pub s3: Rgb, pub border: Rgb, pub text: Rgb, pub text2: Rgb, pub text3: Rgb,
                   pub brand: Rgb, pub on_brand: Rgb, pub danger: Rgb, pub focus: Rgb, pub radius: u32, pub font: String, pub density: f32 }
impl Theme { pub fn v2_default() -> Theme; }
pub fn parse_theme(json: &str) -> (Theme, Vec<String>)
```
json 키는 README 토큰 이름(`bg`, `s1`, `text-2`, `brand`, `radius`, `font`, `density`). `brand` 기본값은 앱 색이 정해지기 전까지 `#f1f1f3`/`#121315`, `font` 기본 `"Segoe UI"`, `radius` 8, `density` 1.0.

- [ ] **Step 1: 실패하는 테스트** — `partial_override_keeps_rest`(`{"bg":"#000000"}` → bg 0,0,0, s1 기본값), `bad_color_ignored_with_warning`(`{"bg":"blue"}` → 기본 bg, 경고 1), `three_digit_hex_ok`(`"#fff"` → 255,255,255), `density_clamped_0_75_to_1_5`, `bad_json_default`.
- [ ] **Step 2:** Run `cargo test --test theme` → FAIL.
- [ ] **Step 3:** 구현.
- [ ] **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `feat(core): theme.json with v2 defaults`

### Task 4: 코어 UI 팩 읽기

**Files:** Create `src/pack.rs`; Test `tests/pack.rs`(tempdir: `tempfile` dev-dependency)

**Interfaces — Consumes:** `parse_layout`, `parse_theme`. **Produces:**
```rust
pub struct UiConfig { pub layout: Layout, pub theme: Theme, pub warnings: Vec<String>, pub source: Option<PathBuf> }
pub fn pack_dir() -> Option<PathBuf>                 // %APPDATA%\AxNox\ui\browser
pub fn load_ui(dir: Option<&Path>, safe_env: bool) -> UiConfig
```
- [ ] **Step 1: 실패하는 테스트** — `no_dir_is_builtin`, `disabled_file_ignored`(`.disabled` 있으면 `source == None`), `safe_env_ignored`, `only_theme_file_uses_builtin_layout`, `broken_layout_warns_and_keeps_theme`(layout.json `{oops` + 정상 theme.json → 테마 적용, 경고에 파일 이름 포함).
- [ ] **Step 2:** Run `cargo test --test pack` → FAIL.
- [ ] **Step 3:** 구현. 경고 앞에 `"layout.json: "`처럼 파일 이름을 붙임. `safe_env`는 앱이 `std::env::var_os("AXNOX_UI_SAFE").is_some()`로 넘김.
- [ ] **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `feat(core): UI pack loading (layout + theme)`

### Task 5: 코어 주소창 해석

**Files:** Create `src/omnibox.rs`; Test `tests/omnibox.rs`

**Interfaces — Produces:**
```rust
pub struct SearchEngine { pub name: String, pub template: String }   // "{q}" 자리에 인코딩된 검색어
impl SearchEngine { pub fn google() -> Self; }                         // https://www.google.com/search?q={q}
pub fn resolve_input(input: &str, engine: &SearchEngine) -> String
```
- [ ] **Step 1: 실패하는 테스트**
```rust
let g = SearchEngine::google();
assert_eq!(resolve_input("naver.com", &g), "https://naver.com/");
assert_eq!(resolve_input("  https://a.com/x?y=1 ", &g), "https://a.com/x?y=1");
assert_eq!(resolve_input("localhost:3000", &g), "http://localhost:3000/");
assert_eq!(resolve_input("127.0.0.1:8080/a", &g), "http://127.0.0.1:8080/a");
assert_eq!(resolve_input("axnox://settings", &g), "axnox://settings");
assert_eq!(resolve_input("hello world", &g), "https://www.google.com/search?q=hello%20world");
assert_eq!(resolve_input("유니티 셰이더", &g), "https://www.google.com/search?q=%EC%9C%A0%EB%8B%88%ED%8B%B0%20%EC%85%B0%EC%9D%B4%EB%8D%94");
assert_eq!(resolve_input("3.14", &g), "https://www.google.com/search?q=3.14");
assert_eq!(resolve_input("a.com b", &g), "https://www.google.com/search?q=a.com%20b");
assert_eq!(resolve_input("javascript:alert(1)", &g), "https://www.google.com/search?q=javascript%3Aalert(1)");
```
- [ ] **Step 2:** Run `cargo test --test omnibox` → FAIL.
- [ ] **Step 3:** 구현. 규칙: 허용 스킴(`http`,`https`,`file`,`axnox`,`about`)이면 그대로(`url` crate 정규화), 공백 있으면 검색, `localhost`/IP(+포트)면 `http://`, 마지막 라벨이 글자 2자 이상인 도메인이면 `https://`, 그 외 검색. 검색어 인코딩은 `percent-encoding`(공백 `%20`, `()`·`.`·`-`·`_`·`~` 유지).
- [ ] **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `feat(core): omnibox input resolution`

### Task 6: 코어 탭 상태 기계 (얼리기·내리기)

**Files:** Create `src/tabs.rs`; Test `tests/tabs.rs`

**Interfaces — Produces:**
```rust
pub type TabId = u64;
pub enum TabState { Live, Frozen, Discarded }
pub struct Tab { pub id: TabId, pub url: String, pub title: String, pub pinned: bool, pub state: TabState,
                 pub audible: bool, pub form_dirty: bool, pub hidden_since: Option<u64> /* 초 */ }
pub struct Policy { pub freeze_after_s: u64, pub discard_after_s: u64 }   // 기본 300, 1800
pub enum Action { Freeze(TabId), Discard(TabId), Thaw(TabId), Restore(TabId) }
pub struct Tabs { /* tabs: Vec<Tab>, active: Option<TabId>, closed: Vec<Tab>(최대 25) */ }
impl Tabs {
  pub fn new() -> Self;
  pub fn open(&mut self, url: &str, after_active: bool, now: u64) -> TabId;
  pub fn close(&mut self, id: TabId, now: u64) -> Option<TabId>;      // 새 활성 탭
  pub fn activate(&mut self, id: TabId, now: u64) -> Vec<Action>;     // Frozen→Thaw, Discarded→Restore
  pub fn move_to(&mut self, id: TabId, index: usize);
  pub fn set_pinned(&mut self, id: TabId, pinned: bool);              // 고정 탭은 항상 앞쪽
  pub fn reopen_closed(&mut self, now: u64) -> Option<TabId>;
  pub fn tick(&mut self, now: u64, p: &Policy) -> Vec<Action>;
  pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab>;
  pub fn list(&self) -> &[Tab]; pub fn active(&self) -> Option<TabId>;
}
```
- [ ] **Step 1: 실패하는 테스트** — `hidden_tab_freezes_after_300s`(299초 → 없음, 300초 → `Freeze`), `frozen_discards_after_1800s`, `active_never_frozen`, `audible_never_frozen`, `pinned_never_frozen_or_discarded`, `form_dirty_never_discarded`(얼리기·내리기 둘 다 없음), `activate_discarded_restores`, `activate_frozen_thaws`, `close_active_picks_right_then_left`, `reopen_closed_restores_url_and_position`, `pinned_moves_front`, `tick_is_idempotent`(같은 now로 두 번 → 두 번째는 빈 목록).
- [ ] **Step 2:** Run `cargo test --test tabs` → FAIL.
- [ ] **Step 3:** 구현. 시간은 인자로만 받음(테스트 가능, 코어에 시계 없음).
- [ ] **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `feat(core): tab lifecycle with freeze/discard policy`

### Task 7: 코어 방문 기록·제안

**Files:** Create `src/history.rs`; Test `tests/history.rs`

**Interfaces — Produces:**
```rust
pub struct Suggestion { pub url: String, pub title: String }
pub struct History { /* rusqlite::Connection */ }
impl History {
  pub fn open(path: &Path) -> Result<Self, String>;  pub fn open_in_memory() -> Result<Self, String>;
  pub fn visit(&self, url: &str, title: &str, at: u64) -> Result<(), String>;
  pub fn suggest(&self, text: &str, limit: usize) -> Result<Vec<Suggestion>, String>;
}
```
- [ ] **Step 1: 실패하는 테스트** — `prefix_matches_host_without_scheme`("you" → `https://www.youtube.com/`; `www.`·스킴 무시), `title_matches`("셰이더" → 제목에 포함된 것), `ranked_by_count_then_recent`, `limit_respected`, `axnox_pages_not_recorded`(`axnox://` 방문은 저장 안 함), `same_url_updates_title`.
- [ ] **Step 2:** Run `cargo test --test history` → FAIL.
- [ ] **Step 3:** 구현. 테이블 `visits(url PRIMARY KEY, title, count, last_at)`, `LIKE` 검색(사용자 입력의 `%`·`_` 이스케이프).
- [ ] **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `feat(core): visit history and suggestions`

### Task 8: 코어 설정·세션 저장

**Files:** Create `src/store.rs`; Test `tests/store.rs`

**Interfaces — Produces:**
```rust
pub struct Settings { pub search: SearchEngine, pub freeze_after_min: u32, pub discard_after_min: u32,
                      pub adblock: bool, pub animations: bool, pub restore_session: bool }   // 기본 Google,5,30,true,true,true
pub struct SessionTab { pub url: String, pub title: String, pub pinned: bool }
pub struct Session { pub version: u32, pub tabs: Vec<SessionTab>, pub active: usize }
pub fn data_dir() -> Option<PathBuf>                                 // %APPDATA%\AxNox Browser
pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> (T, Option<String>)   // 깨지면 기본값 + path.bad 백업 + 경고
pub fn save_json<T: Serialize>(path: &Path, v: &T) -> Result<(), String>               // 임시 파일 → rename
impl Settings { pub fn policy(&self) -> Policy; }
```
- [ ] **Step 1: 실패하는 테스트** — `settings_roundtrip`, `missing_file_is_default_no_warning`, `corrupt_file_backed_up`(`settings.json.bad` 생김, 기본값 반환, 경고 Some), `unknown_fields_ignored`, `newer_session_version_starts_empty`(version 99 → 빈 세션 + 백업), `policy_converts_minutes`(5분 → 300초), `save_is_atomic`(저장 후 `.tmp` 없음).
- [ ] **Step 2:** Run `cargo test --test store` → FAIL.
- [ ] **Step 3:** 구현.
- [ ] **Step 4:** Run `cargo test` (전체) → PASS.
- [ ] **Step 5:** Commit `feat(core): settings and session persistence`

### Task 9: Slint 화면 — 레이아웃·테마 그리기

**Files:** Create `app/ui/theme.slint`(글로벌 `Theme`), `app/ui/bar.slint`(막대 + 부품), `app/ui/tabstrip.slint`(가로/세로 공용), `app/ui/address.slint`, `app/src/chrome.rs`; Modify `app/ui/main.slint`, `app/src/main.rs`

**Interfaces — Consumes:** `UiConfig`, `Tabs`, `Item`, `Edge`. **Produces:**
```rust
pub struct Chrome { /* MainWindow handle */ }
impl Chrome {
  pub fn new(cfg: &UiConfig, animations: bool) -> Result<Chrome, String>;
  pub fn set_tabs(&self, tabs: &[Tab], active: Option<TabId>);
  pub fn set_address(&self, url: &str, loading: bool);
  pub fn content_rect(&self) -> (i32, i32, u32, u32);         // 물리 픽셀, 웹뷰 배치용
  pub fn on_event(&self, f: impl Fn(ChromeEvent) + 'static);
}
pub enum ChromeEvent { Back, Forward, Reload, NewTab, CloseTab(TabId), ActivateTab(TabId), MoveTab(TabId, usize),
                       Submit(String), AddressTyping(String), Menu, ContentResized }
```
Slint 쪽: 4개 가장자리 막대를 `for item in bar.items`로 그리고 부품 종류는 `int` enum으로 분기. `AutoHide` 막대는 4px 가장자리 감지 영역 + 호버 시 슬라이드(애니메이션 시간은 `Theme.anim-ms`, animations=false면 0). `main.rs`에서 `slint::BackendSelector`로 winit + software 렌더러 강제.

- [ ] **Step 1:** 구현 후 `cargo build -p axnox-browser` → 성공.
- [ ] **Step 2:** 팩 없이 실행(패키지 밖 WMI, `.claude/browser-run.ps1` 새로 작성: 빌드 exe 실행 + 창 캡처 `D:\...\Axnox_Browser\.verify\*.png`) → 기본 레이아웃 캡처.
- [ ] **Step 3:** spec 예시 `layout.json`(세로 탭 왼쪽 자동 숨김)을 시험용 팩 폴더에 두고(`AXNOX_BROWSER_UI_DIR` 환경 변수로 경로 지정 — 시험 전용) 실행 → 캡처에 왼쪽 세로 탭이 가장자리 호버 때만 나옴.
- [ ] **Step 4:** idle CPU 확인: 창을 띄우고 60초 동안 프로세스 CPU 시간 증가 측정(`Get-Process` 2회) → < 0.06초(0.1%).
- [ ] **Step 5:** Commit `feat(app): Slint chrome driven by layout and theme`

### Task 10: 웹뷰 탭 연결 (WebView2 via wry)

**Files:** Create `app/src/webview/mod.rs`(OS 무관 trait), `app/src/webview/windows.rs`, `app/src/browser.rs`(코어 `Tabs` ↔ Chrome ↔ 웹뷰 조정), `app/src/inject/dirty.js`

**Interfaces — Consumes:** `Chrome`, `ChromeEvent`, `Tabs`, `resolve_input`, `History`. **Produces:**
```rust
pub trait PageView {
  fn navigate(&self, url: &str); fn back(&self); fn forward(&self); fn reload(&self);
  fn set_bounds(&self, x: i32, y: i32, w: u32, h: u32); fn set_visible(&self, v: bool);
  fn find(&self, text: &str, forward: bool); fn close(self: Box<Self>);
}
pub enum PageEvent { Url(String), Title(String), Loading(bool), Favicon(Vec<u8>), NewWindow(String),
                     FullScreen(bool), Audible(bool), FormDirty(bool), Accelerator(String) }
pub fn create_page(parent: &impl HasWindowHandle, url: &str, events: Sender<(TabId, PageEvent)>, id: TabId) -> Result<Box<dyn PageView>, String>;
```
- 공용 `WebView2` 환경 하나(사용자 데이터 `%LOCALAPPDATA%\AxNox Browser\WebView2\`), 탭마다 `wry::WebViewBuilder::build_as_child`.
- `NewWindowRequested` → 새 탭, `ContainsFullScreenElementChanged` → 막대 숨김, `IsDocumentPlayingAudioChanged` → `Audible`, `AcceleratorKeyPressed`로 Ctrl+T/W/L/F/Tab/Shift+T, F5, Alt+←/→ 를 앱이 처리.
- `dirty.js`: 폼 요소 `input` 이벤트 → `FormDirty(true)`, 제출·탐색 시 false (`window.chrome.webview.postMessage`).
- 기록: `Url`+`Title` 들어올 때 `History::visit`. 주소창 입력 중 `History::suggest(text, 8)`를 드롭다운으로.

- [ ] **Step 1:** 구현 후 `cargo build` → 성공.
- [ ] **Step 2:** 실행해 확인(캡처): 주소 입력 → 이동, 검색어 → Google, 탭 3개 열고 끌어 순서 바꾸기, 닫기·Ctrl+Shift+T, `target=_blank` 링크 → 새 탭, YouTube 전체 화면 → 막대 사라짐, Ctrl+F.
- [ ] **Step 3:** 배율 확인(Review Focus 5): Windows 배율 150%에서 실행 → 웹뷰 가장자리가 막대와 겹치거나 틈이 없음(캡처 확대), 창을 다른 모니터로 옮긴 뒤에도 같음(`ScaleFactorChanged` 처리).
- [ ] **Step 4:** Commit `feat(app): WebView2 tabs wired to core`

### Task 11: 내부 페이지 `axnox://newtab`·`axnox://settings`

**Files:** Create `app/pages/newtab.html`, `app/pages/settings.html`, `app/pages/base.css`(시리즈 v2 `base.css` 복사본), `app/pages/settings.js`, `app/src/pages.rs`

**Interfaces — Consumes:** `Settings`, `save_json`. **Produces:** `pub fn register(builder: WebViewBuilder) -> WebViewBuilder`(커스텀 프로토콜 `axnox`, 파일은 `include_bytes!`), IPC 메시지 `{"cmd":"settings_get"}` / `{"cmd":"settings_set","value":{...}}`(axnox 페이지에서 온 것만 받음 — 출처 검사).

- [ ] **Step 1:** 구현. 설정 화면 항목: 검색 엔진(Google·Naver·DuckDuckGo·Bing·직접 입력 `{q}`), 얼리기/내리기 분, 광고 차단, 애니메이션, 세션 복원, "UI 팩 폴더 열기" 버튼, 팩 경고 목록.
- [ ] **Step 2:** 실행 확인: 새 탭 = newtab, 설정 변경 → 껐다 켜도 유지, 일반 사이트에서 `postMessage({"cmd":"settings_set"...})` → 무시됨(웹뷰 개발자 도구 콘솔로 시험).
- [ ] **Step 3:** Commit `feat(app): internal newtab and settings pages`

### Task 12: 가벼움 — 얼리기·내리기·효율 모드

**Files:** Create `app/src/lean/mod.rs`, `app/src/lean/windows.rs`; Modify `app/src/browser.rs`

**Interfaces — Consumes:** `Tabs::tick`, `Action`, `Policy`. **Produces:**
```rust
pub fn freeze(view: &dyn PageView);   // MemoryUsageTargetLevel=Low + TrySuspend (숨김 상태에서만)
pub fn thaw(view: &dyn PageView);     // Resume + Normal
pub fn set_background_eco(view: &dyn PageView, eco: bool);   // 해당 탭 렌더러 PID(GetProcessExtendedInfos의 프레임 정보)에 EcoQoS on/off
```
- `browser.rs`: 30초 간격 저빈도 타이머에서만 `tick`(화면 다시 그리기와 무관). `Discard` → 웹뷰 `close`, `Restore` → 새로 만들고 저장된 주소로.
- 탭 숨길 때 `set_background_eco(true)`, 보일 때 false. 여러 탭이 한 렌더러를 공유하면 그 렌더러의 탭이 모두 숨었을 때만 eco.

- [ ] **Step 1:** 구현. 시험용 환경 변수 `AXNOX_BROWSER_POLICY_SCALE=60`이면 정책 시간을 1/60로(5분 → 5초).
- [ ] **Step 2:** 실행 확인(시험 배율): 숨긴 탭 5초 뒤 렌더러 CPU 0·작업 집합 감소(`Get-Process msedgewebview2`), 30초 뒤 탭 내림(탭 줄에 흐린 표시), 누르면 다시 불러옴. YouTube 재생 탭은 숨겨도 계속 재생. 폼에 글자 입력한 탭은 안 내려감.
- [ ] **Step 3:** Commit `feat(app): freeze, discard and EcoQoS for hidden tabs`

### Task 13: 광고·추적 차단

**Files:** Create `app/src/adblock.rs`, `app/extensions/ubol/`(uBlock Origin Lite 공식 릴리스 압축 해제본 + `LICENSE.txt`, 출처 URL·버전을 `app/extensions/README.md`에)

**Interfaces — Produces:** `pub fn enable(env: &ICoreWebView2Environment, on: bool) -> Result<(), String>`(환경 옵션 `AreBrowserExtensionsEnabled=true`, 프로필 `AddBrowserExtension`/`Enable`).

- [ ] **Step 1:** uBO Lite를 GitHub 공식 릴리스(chromium 빌드)에서 받아 별도 폴더에 풀고 manifest 확인(받은 파일은 데이터로만 취급).
- [ ] **Step 2:** 구현, 설정 `adblock` 토글과 연결.
- [ ] **Step 3:** 확인: 광고 많은 뉴스 사이트에서 차단 켬/끔 캡처 비교, 네트워크 요청 수(개발자 도구) 감소.
- [ ] **Step 4:** 대체안 비교는 Task 15 벤치에서(필요하면 `adblock-rust` + `WebResourceRequested`로 바꾸는 결정을 ADR 002에).
- [ ] **Step 5:** Commit `feat(app): bundled uBlock Origin Lite`

### Task 14: 세션 복원·닫은 탭

**Files:** Modify `app/src/browser.rs`

**Interfaces — Consumes:** `Session`, `load_json`/`save_json`, `Tabs::reopen_closed`.

- [ ] **Step 1:** 탭이 바뀔 때마다(열기·닫기·이동·주소 변경) 2초 디바운스로 `session.json` 저장, 종료 시 즉시 저장. 시작 시 `restore_session`이면 탭을 `Discarded` 상태로 만들고 활성 탭만 불러옴.
- [ ] **Step 2:** 확인: 탭 5개(고정 1) → 종료 → 실행 → 순서·고정 같고 활성 탭만 로드(나머지 렌더러 없음). 작업 관리자로 강제 종료 후에도 2초 전 상태 복원. `session.json`을 깨뜨려 실행 → 빈 새 탭 + `.bad` 백업.
- [ ] **Step 3:** Commit `feat(app): session restore`

### Task 15: 벤치·설치 파일·문서

**Files:** Create `tools/bench.ps1`, `docs/Bench/2026-12-xx_v0.1.0.md`, `packager.toml`(또는 `app/Cargo.toml`의 `[package.metadata.packager]`), `.claude/install-browser-outside.ps1`(시리즈 루트), `docs/Smoke/browser_smoke.md`, `docs/Releases/v0.1.0_release.md`; Modify 루트 `WorkList.md`, `CLAUDE.md` §5(미리보기 없음 메모)·§7

- [ ] **Step 1:** `bench.ps1`: 패키지 밖에서 AxNox Browser와 Edge(새 프로필 `--user-data-dir`)를 같은 10개 URL로 열고(3개 숨김 상태), 60초 idle + 30초 자동 스크롤 동안 프로세스 트리 CPU 시간·개인 메모리를 5초 간격 기록 → CSV + 요약 표. 광고 차단 켬/끔 둘 다.
- [ ] **Step 2:** 엔진 플래그 후보(`AdditionalBrowserArguments`, 보안 무관한 것만 — 예: 쓰지 않는 Edge 기능, 백그라운드 네트워킹)를 하나씩 켜고 벤치 → 효과 있는 것만 `app/src/webview/windows.rs`에 남기고 목록·수치를 ADR 002에. 실행 → `docs/Bench/`에 결과. 목표: 브라우저 프로세스 idle < 0.1%, 트리 전체 Edge 대비 ↓. 못 미치면 원인 기록하고 WorkList 할 일로.
- [ ] **Step 3:** `cargo packager --release` NSIS 설치 파일 → `install-browser-outside.ps1`(WMI, `/S /D=...\Build\AxNox Browser`, 리포트 `.claude/install-browser-outside.log`)로 설치·실행 확인.
- [ ] **Step 4:** 스모크 체크리스트(사용자가 직접): 주소·검색·탭·고정·닫은 탭·전체 화면·찾기·설정·팩 바꾸기·잘못된 팩·세션 복원·차단 켬/끔.
- [ ] **Step 5:** WorkList 완료 + CLAUDE.md 작업 기록(같은 작업 안에서), Commit `docs: v0.1.0 bench, smoke, release notes`
