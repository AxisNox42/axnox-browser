# 화면 나누기 · 떠 있는 창 · PIP 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 탭 여러 개를 칸으로 나눠 보고(기본 2칸+비율, 자유 모드), 탭을 떠 있는 창·PIP로 띄운다.

**Architecture:** 나눔 트리·떠 있는 창 목록·보이는 탭 집합은 OS 무관 코어(`src/split.rs`)에 두고 단위 테스트한다. 앱은 칸마다 웹뷰 `set_bounds`. 경계선·포커스 테두리는 칸 사이 틈에 Slint가 그린다. 떠 있는 창·PIP는 Slint 창을 하나 더 만들고 wry `WebViewExtWindows::reparent`로 웹뷰를 옮긴다.

**Tech Stack:** Rust, Slint 1.18(winit, software), wry 0.58(`reparent`), webview2-com 0.39, `windows` 크레이트(SetWindowPos·GWLP_HWNDPARENT·레이어드 창).

**Spec:** `Axnox_Browser/docs/Plans/2026-12-07_split-pip_spec.md`

## Global Constraints
- 시작 조건: 지금 커밋 안 된 작업(다운로드·Space·가운데 검색바·가볍게)을 먼저 커밋한 뒤 시작한다. 그 작업을 되돌리거나 섞어 커밋하지 않는다.
- 모드 `split_mode`: `"simple"`(기본)·`"tile"`·`"float"`. simple 최대 2칸, tile 최대 6칸(`MAX_PANES = 6`).
- 칸 최소 240×160 논리 px(`MIN_PANE`), 칸 사이 틈 6px(`GAP`), 포커스 테두리 2px 앱 색 `#6c7bff`(칸이 2개 이상일 때만).
- 끌어 놓기 가장자리 구역 = 칸 크기의 25%.
- 단축키: Ctrl+Alt+\ 오른쪽 나누기, Ctrl+Alt+- 아래 나누기, Ctrl+Alt+U 나누기 풀기, Ctrl+Alt+P PIP.
- 떠 있는 창 머리 28px, 기본 크기 = 페이지 영역의 45%. `float_confine` 기본 `true`.
- PIP 기본 480×270, 모니터 작업 영역 오른쪽 아래 16px 띄움, topmost, `WS_EX_TOOLWINDOW`.
- 사용자에게 보이는 글은 한국어. 안내 문구(그대로 씀):
  - "설정 > 화면 나누기에서 '자유'를 켜면 더 나눌 수 있어요"
  - "이 페이지에서 영상을 찾지 못했습니다"
- 가만히 있을 때 타이머·폴링 추가 금지(가벼움 1순위). 끌기 중에만 이벤트로 처리.
- 실앱 확인은 Claude 셸 가상화(CLAUDE.md §3.1) 때문에 `--data-dir` 스크래치 시험 인스턴스나 패키지 밖(WMI) 실행으로, 입력은 `.claude/browser-input.ps1`, 캡처는 `.claude/browser-print.ps1`.
- 커밋은 `Axnox_Browser` 저장소에, 메시지 끝에 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus
1. 칸의 탭이 X·Ctrl+W 말고 페이지 `window.close`나 다운로드 팝업 자동 닫기로 닫힘 → 형제 칸이 자리를 채우고 빈 영역이 남지 않아야 함(Task 1 `remove_collapses`, Task 4 스모크 8).
2. 창을 아주 작게 줄여 최소 칸 크기를 못 지킴 → 칸이 겹치거나 음수 크기가 되지 않고 비율로 나눠야 함(Task 1 `tiny_area_no_overlap`).
3. 떠 있는 창·PIP의 탭이 숨은 탭 취급돼 2분 뒤 얼려짐 → 보이는 한 얼리지 않아야 함(Task 2 `tick_skips_floats`).
4. 메인 창을 DPI가 다른 모니터로 옮기거나 크기를 줄임 → 갇힌 떠 있는 창이 따라와 페이지 영역 안에 있어야 함(Task 2 `clamp_after_shrink`, Task 7 스모크 4).
5. 일회성 탭이 낀 묶음을 저장하고 `restore_session` 끔으로 재시작 → 묶음이 줄거나 풀리고 존재하지 않는 탭을 가리키지 않아야 함(Task 3 `restore_drops_missing`).

---

### Task 1: 코어 나눔 트리

**Files:**
- Create: `src/split.rs`
- Modify: `src/lib.rs`(`pub mod split;`)
- Test: `tests/split.rs`

**Interfaces:**
- Produces:
  - `pub type GroupId = u64;`
  - `pub enum Dir { Row, Col }`(Row = 좌우), `pub enum Side { Left, Right, Top, Bottom }`
  - `pub enum SplitMode { Simple, Tile, Float }` + `SplitMode::from_key(&str) -> SplitMode`(모르는 값은 Simple), `max_panes(self) -> usize`(2/6/6)
  - `#[derive(Clone, Copy, PartialEq, Debug)] pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }`
  - `pub enum Node { Leaf(TabId), Split { dir: Dir, ratio: f32, a: Box<Node>, b: Box<Node> } }`
  - `pub struct Group { pub id: GroupId, pub root: Node, pub focus: TabId }`
  - `pub enum SplitErr { Full, Same, Missing }`
  - `pub struct Divider { pub path: Vec<bool>, pub dir: Dir, pub rect: Rect }`(path: 루트에서 b쪽이면 true)
  - `pub struct Board`, 메서드:
    - `split(&mut self, target: TabId, new: TabId, side: Side, mode: SplitMode) -> Result<GroupId, SplitErr>`
    - `remove(&mut self, tab: TabId) -> Option<GroupId>`(남은 묶음; 풀렸으면 None)
    - `ungroup(&mut self, g: GroupId) -> Vec<TabId>`
    - `group_of(&self, tab: TabId) -> Option<&Group>`
    - `set_focus(&mut self, tab: TabId)`
    - `replace(&mut self, old: TabId, new: TabId) -> bool`
    - `members(&self, g: GroupId) -> Vec<TabId>`(왼쪽·위 먼저)
    - `pub fn pane_rects(root: &Node, area: Rect, gap: f32) -> Vec<(TabId, Rect)>`
    - `pub fn dividers(root: &Node, area: Rect, gap: f32) -> Vec<Divider>`
    - `set_ratio(&mut self, g: GroupId, path: &[bool], pos: f32, area: Rect, gap: f32)`(pos는 경계선의 새 x 또는 y; `MIN_PANE`을 지키게 자름)
  - 상수 `MAX_PANES = 6`, `MIN_PANE: (f32, f32) = (240.0, 160.0)`, `GAP = 6.0`

- [ ] **Step 1: 실패하는 테스트 작성** — `tests/split.rs`

```rust
#[test] fn split_makes_group_half_half() {
    let mut b = Board::default();
    let g = b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    let r = pane_rects(&b.group_of(1).unwrap().root, Rect{x:0.,y:0.,w:1006.,h:600.}, 6.);
    assert_eq!(r, vec![(1, Rect{x:0.,y:0.,w:500.,h:600.}), (2, Rect{x:506.,y:0.,w:500.,h:600.})]);
    assert_eq!(b.group_of(2).unwrap().id, g);
}
#[test] fn simple_mode_refuses_third() {
    let mut b = Board::default();
    b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    assert!(matches!(b.split(2, 3, Side::Bottom, SplitMode::Simple), Err(SplitErr::Full)));
    assert!(b.split(2, 3, Side::Bottom, SplitMode::Tile).is_ok());
}
#[test] fn tile_mode_caps_at_six() { /* 1..=6 나눈 뒤 7번째 Err(Full) */ }
#[test] fn left_side_puts_new_first() { /* split(1,2,Left) → members == [2,1] */ }
#[test] fn remove_collapses() {
    // 1|(2/3) 에서 2 제거 → 1|3, 3 제거 → 묶음 풀림(group_of(1) == None), remove 반환 None
}
#[test] fn remove_focus_moves_to_sibling() { /* focus=2, remove(2) → focus==3 */ }
#[test] fn set_ratio_clamps_to_min_pane() {
    // 폭 1006 좌우 2칸, pos=50 → 왼쪽 칸 w == 240, pos=990 → 오른쪽 칸 w == 240
}
#[test] fn tiny_area_no_overlap() {
    // 3칸 tile, area 300x100 → 모든 rect w>=1,h>=1, 서로 안 겹침, area 안
}
#[test] fn dividers_match_gaps() { /* 좌우 2칸: dividers.len()==1, rect == {x:500,y:0,w:6,h:600}, dir==Row */ }
#[test] fn replace_keeps_shape() { /* replace(2, 9) → members == [1,9] */ }
#[test] fn same_tab_refused() { /* split(1,1,..) == Err(Same) */ }
```

- [ ] **Step 2: 실패 확인** — `cargo test --test split` → 컴파일 실패(`split` 없음)
- [ ] **Step 3: `src/split.rs` 구현** — 이진 트리 재귀. `pane_rects`: 갈래마다 `(len - gap) * ratio`로 a, 나머지로 b. 최소 크기를 못 지키는 좁은 영역은 비율 그대로(겹침 없이, 1px 이상)만 보장. `split`이 이미 묶음 안의 `target`이면 그 잎을 `Split{dir, ratio:0.5}`로 바꾼다(Left/Top이면 new가 a). `new`가 다른 묶음에 있으면 먼저 거기서 `remove`.
- [ ] **Step 4: 통과 확인** — `cargo test --test split` → 전부 PASS
- [ ] **Step 5: 커밋** — `split: core split tree (groups, pane rects, dividers, ratios)`

### Task 2: 코어 떠 있는 창 + 보이는 탭 집합

**Files:**
- Modify: `src/split.rs`, `src/tabs.rs:51-57,139-158,273-291`
- Test: `tests/split.rs`, `tests/tabs.rs`

**Interfaces:**
- Consumes: Task 1의 `Board`, `Rect`, `GroupId`
- Produces:
  - `pub struct Float { pub tab: TabId, pub rect: Rect, pub pip: bool }`(pip면 rect는 화면 좌표, 아니면 메인 창 클라이언트 좌표, 둘 다 논리 px)
  - `Board::float(&mut self, tab: TabId, rect: Rect, pip: bool)`(묶음에 있으면 먼저 `remove`), `unfloat(&mut self, tab) -> Option<Float>`, `floats(&self) -> &[Float]`, `float_of(&self, tab) -> Option<&Float>`, `raise(&mut self, tab)`(목록 끝 = 맨 위)
  - `pub fn clamp_inside(r: Rect, area: Rect) -> Rect`(크기는 area보다 크면 줄이고, 위치는 안으로 밀기)
  - `Board::visible(&self, active: Option<TabId>) -> Vec<TabId>`(active의 묶음 전체 또는 [active], 그리고 모든 float의 탭, 중복 없이)
  - `Tabs::set_shown(&mut self, ids: &[TabId], now: u64)`: 보이는 탭은 `hidden_since = None`, 빠진 탭은 `Some(now)`. `tick`은 `active` 대신 보이는 집합 전체를 건너뜀.

- [ ] **Step 1: 실패하는 테스트**
  - `tests/split.rs`: `float_removes_from_group`(1|2에서 float(2) → 묶음 풀림, floats().len()==1), `visible_includes_group_and_floats`(1|2 묶음 + float 5 → visible(Some(1)) == [1,2,5]), `clamp_after_shrink`(rect {x:700,y:500,w:400,h:300}, area {0,0,800,600} → {x:400,y:300,w:400,h:300}; area {0,0,300,200} → {x:0,y:0,w:300,h:200}), `raise_moves_last`.
  - `tests/tabs.rs`: `tick_skips_floats`(탭 3개, set_shown(&[a, c]), 10분 뒤 tick → c에 Freeze/Discard 없음, b만 대상), `set_shown_restarts_hidden_clock`(빠진 탭의 hidden_since == Some(now)).
- [ ] **Step 2: 실패 확인** — `cargo test --test split --test tabs` → 컴파일 실패
- [ ] **Step 3: 구현** — `Tabs`에 `shown: Vec<TabId>` 필드. `activate`는 지금처럼 동작하되 `shown`에 active를 넣는다(기존 테스트 유지).
- [ ] **Step 4: 통과 확인** — `cargo test` 전체 PASS(기존 tabs 테스트 포함)
- [ ] **Step 5: 커밋** — `split: floating panes, visible set; tabs: visible tabs never freeze`

### Task 3: 세션 v2 · 설정 필드

**Files:**
- Modify: `src/store.rs:27-118`, `src/split.rs`
- Test: `tests/store.rs`, `tests/split.rs`

**Interfaces:**
- Consumes: `Board`, `Node`, `Float`
- Produces:
  - `SESSION_VERSION = 2`. `Session`에 `#[serde(default)] groups: Vec<SessionGroup>`, `#[serde(default)] floats: Vec<SessionFloat>`
  - `pub enum SessionNode { Leaf(usize), Split { row: bool, ratio: f32, a: Box<SessionNode>, b: Box<SessionNode> } }`(usize = `Session.tabs` 순번), `pub struct SessionGroup { pub root: SessionNode, pub focus: usize }`, `pub struct SessionFloat { pub tab: usize, pub rect: [f32; 4] }`
  - `Board::to_session(&self, index_of: &dyn Fn(TabId) -> Option<usize>) -> (Vec<SessionGroup>, Vec<SessionFloat>)`(pip 제외)
  - `Board::from_session(groups: &[SessionGroup], floats: &[SessionFloat], id_of: &dyn Fn(usize) -> Option<TabId>) -> Board`(없는 탭은 잎 제거, 1칸이면 풀기)
  - `Settings`에 `split_mode: String`(기본 `"simple"`), `float_confine: bool`(기본 `true`)

- [ ] **Step 1: 실패하는 테스트** — `tests/store.rs`: `old_session_loads_without_groups`(v1 JSON → groups 비어 있음), `settings_defaults_split`(`split_mode=="simple"`, `float_confine`). `tests/split.rs`: `session_roundtrip`(1|(2/3) + float 4 + pip 5 → 저장·복원 → 같은 트리, floats 1개), `restore_drops_missing`(id_of가 탭 2에 None → 1|3; 2·3 둘 다 None → 묶음 없음).
- [ ] **Step 2: 실패 확인** — `cargo test --test store --test split`
- [ ] **Step 3: 구현**
- [ ] **Step 4: 통과 확인** — `cargo test` 전체 PASS
- [ ] **Step 5: 커밋** — `store: session v2 with split groups and floats; split settings`

### Task 4: 앱 — 여러 칸 보이기·경계선·포커스·명령

**Files:**
- Create: `app/src/panes.rs`(칸 배치: 코어 rect → 물리 px, 칸별 구멍 계산)
- Modify: `app/src/browser.rs`(`shown: Option<TabId>` → `shown: Vec<TabId>`, `board: Board`; `show_active`, `reveal`, `layout`, `refresh_eco`, `set_minimized`, `close_tab`, `sleep_tab`, `remove_tab`, `page_event`의 `Focused`, `menu`, `key`, `session`/`restore`), `app/src/eco.rs:37`(`visible: Option<ICoreWebView2>` → `visible: &[ICoreWebView2]`), `app/src/events.rs`(`Ev::Divider(usize, f32, bool)`, `Ev::Split(Side)`, `Ev::Ungroup`, `Ev::SplitWith(TabId, Side)`; `Shortcut::SplitRight`, `SplitDown`, `Ungroup`, `Pip`), `app/src/webview/windows.rs`(`shortcut()`에 Ctrl+Alt+\ / - / U / P), `app/ui/bridge.slint`(`panes: [PaneBox]`, `dividers: [DividerBox]`, `callback divider-moved(int, length, bool)`), `app/ui/main.slint`(페이지 영역 위에 `PaneFrames` 그리기), `app/ui/parts.slint`(탭 오른쪽 클릭 메뉴 "오른쪽에 나란히"·"아래에 나란히"·"나누기 풀기"), `app/src/chrome.rs`

**Interfaces:**
- Consumes: Task 1~3 전부
- Produces:
  - `panes::place(board: &Board, active: TabId, area: Rect) -> Vec<(TabId, Rect)>`(묶음 없으면 area 하나)
  - `panes::holes_for(pane: Rect, holes: &[[f32;4]]) -> Vec<[f32;4]>`(칸 기준 좌표로 겹치는 부분만)
  - `Browser::visible(&self) -> Vec<TabId>`(= `board.visible(tabs.active())`) — Task 5~8이 씀
  - `Browser::split_with(&mut self, other: TabId, side: Side)`, `Browser::split_new(&mut self, side: Side)`(빈 칸 → 가운데 검색바, 입력 시 그 칸에 새 탭), `Browser::ungroup(&mut self)`
  - Slint `struct PaneBox { x, y, w, h: length, focused: bool }`, `struct DividerBox { x, y, w, h: length, vertical: bool }`

- [ ] **Step 1: 실패하는 테스트** — `app/src/panes.rs` 안 `#[cfg(test)]`: `single_tab_fills_area`, `holes_clipped_per_pane`(창 좌표 구멍 {0,0,300,40}이 오른쪽 칸 {506,0,500,600}엔 없음, 왼쪽 칸엔 {0,0,300,40}).
- [ ] **Step 2: 실패 확인** — `cargo test -p axnox-browser-app panes`(패키지 이름은 `app/Cargo.toml`의 것)
- [ ] **Step 3: 구현** — 보이는 탭이 바뀔 때 빠진 페이지는 `show(false)`+`trim`, 들어온 페이지는 `reveal`. `simple`에서 `SplitErr::Full`이면 안내 문구를 `set_notice`로. 페이지 `Focused` → 그 탭이 보이는 묶음에 있으면 `tabs.activate`+`board.set_focus`. 레이아웃은 바꾸지 않고 chrome만 갱신. 경계선 끌기 중(`done=false`)에도 `set_ratio`+`layout`, `done=true`면 세션 저장 예약.
- [ ] **Step 4: 통과 확인** — `cargo test` 전체 + `cargo build --release`
- [ ] **Step 5: 실앱 스모크**(시험 인스턴스, 입력·캡처 스크립트)
  1. 탭 2개 → 오른쪽 클릭 "오른쪽에 나란히" → 두 페이지가 나란히, 포커스 테두리
  2. 경계선 끌기 → 비율이 바뀌고 최소 240에서 멈춤
  3. 오른쪽 페이지 클릭 → 주소창이 그 칸 주소로
  4. Ctrl+Alt+\ → 새 칸 + 가운데 검색바, 입력 → 그 칸에 열림
  5. simple 모드에서 3번째 나누기 → 안내 문구
  6. 다른 탭으로 전환 → 두 칸 숨김, 묶음 탭 다시 누르면 둘 다 보임
  7. 창 아주 작게 → 겹침·검은 영역 없음
  8. 칸 탭 Ctrl+W → 남은 칸이 가득 참
  9. 사이드바 떠 있는 패널 호버 → 칸 두 개 모두 구멍이 맞게 뚫림
  - 문제가 나오면 CLAUDE.md §4.1 규칙대로 WorkList 할 일에 먼저 적고 고친다.
- [ ] **Step 6: 커밋** — `app: show split groups side by side, dividers, pane focus, split commands`

### Task 5: 사이드바 묶음 한 줄 · 함께 끌기

**Files:**
- Modify: `app/src/chrome.rs`(`tab_rows`가 묶음을 한 줄로: `TabRow`에 `group: int`, `icons: [image]` 최대 4, `floating: bool`), `app/ui/parts.slint`(묶음 줄 그리기, ◳ 표시, 가로 탭 막대 연결선), `src/tabs.rs`(`move_block(&mut self, ids: &[TabId], index: usize)` — 묶음 탭을 붙은 채로 옮김), `app/src/browser.rs`(묶음 줄 X = 묶음 탭 모두 닫기/Space는 잠재우기, 줄 누르기 = 포커스 탭 활성)
- Test: `tests/tabs.rs`

**Interfaces:**
- Consumes: `Board::members`, `Board::float_of`, `Browser::visible`
- Produces: `Tabs::move_block`. `split`이 묶음을 만들 때 `new` 탭을 `target` 바로 뒤로 옮긴다(`Browser::split_with` 안에서 `move_block` 사용).

- [ ] **Step 1: 실패하는 테스트** — `move_block_keeps_together`([1,2,3,4,5]에서 [2,3]을 4번째 자리로 → [1,4,2,3,5]), `move_block_respects_space_divider`(일회성 묶음을 Space 쪽으로 옮기면 둘 다 pinned).
- [ ] **Step 2: 실패 확인** — `cargo test --test tabs`
- [ ] **Step 3: 구현**
- [ ] **Step 4: 통과 확인** — `cargo test` + 릴리스 빌드
- [ ] **Step 5: 실앱 스모크** — 묶음이 한 줄(파비콘 2개), 끌어서 옮기면 둘이 같이, 구분선 넘기면 둘 다 Space, 줄 X → 둘 다 닫힘, Ctrl+Shift+T 두 번 → 하나씩 돌아옴, 위 탭 프리셋에서 연결선
- [ ] **Step 6: 커밋** — `app: split groups as one sidebar row, grouped tabs move together`

### Task 6: 탭을 페이지 위로 끌어 나누기 · 놓을 자리 안내

**Files:**
- Create: `app/src/dropguide.rs`(레이어드·클릭 통과·topmost 아닌 owned 창 하나, `show(rect_px)`/`hide()`, 앱 색 35% 불투명), `src/split.rs`에 `pub fn drop_zone(pane: Rect, x: f32, y: f32) -> Option<Side>`(가장자리 25% → Side, 가운데 → None = 바꾸기)
- Modify: `app/ui/parts.slint`(탭 끌기 중 커서가 페이지 영역이면 `tab-drag-over(id, x, y)`·놓을 때 `tab-drop-page(id, x, y)`), `app/src/events.rs`(`Ev::TabDragOver(TabId, f32, f32)`, `Ev::TabDropPage(TabId, f32, f32)`), `app/src/browser.rs`
- Test: `tests/split.rs`

**Interfaces:**
- Consumes: `panes::place`, `Browser::split_with`, `Board::replace`, `Board::float`
- Produces: `split::drop_zone`

- [ ] **Step 1: 실패하는 테스트** — `drop_zone_edges`(칸 {0,0,400,400}: (10,200)→Left, (390,200)→Right, (200,10)→Top, (200,390)→Bottom, (200,200)→None; 모서리 (10,10)은 가장자리까지 거리가 더 가까운 쪽, 같으면 Left/Right 우선)
- [ ] **Step 2: 실패 확인**
- [ ] **Step 3: 구현** — 끌기 중 마우스는 누른 Slint 창이 계속 받는지 먼저 확인한다(winit 캡처). 안 받으면 끌기 시작 때 `SetCapture`. `float` 모드면 안내 상자 대신 놓은 자리에 떠 있는 창(Task 7 이후 연결; 그 전엔 tile처럼).
- [ ] **Step 4: 통과 확인** — 테스트 + 릴리스 빌드
- [ ] **Step 5: 실앱 스모크**(`browser-input.ps1`의 `down`·`up`·`shot`) — 4방향·가운데 놓기, 페이지 밖에서 놓으면 지금처럼 순서 바꾸기, 안내 상자가 남지 않음
- [ ] **Step 6: 커밋** — `app: drag a tab onto the page to split, drop guide`

### Task 7: 떠 있는 창

**Files:**
- Create: `app/ui/float.slint`(`FloatWindow`: 머리 28px — 파비콘·제목·"원래대로"·닫기, 머리 끌기 콜백), `app/src/float.rs`(`FloatWin { ui: FloatWindow, tab: TabId }`; 만들기·HWND 얻기·owner 설정(`SetWindowLongPtrW(GWLP_HWNDPARENT)`)·`WS_THICKFRAME`으로 가장자리 크기 조절·머리 끌기(`ReleaseCapture`+`WM_NCLBUTTONDOWN HTCAPTION`)·크기/위치 바뀜 → `Ev::FloatMoved(TabId, Rect)`)
- Modify: `app/src/webview/windows.rs`(`Page::reparent(&self, hwnd: isize) -> Result<(), String>` = wry `reparent`), `app/src/browser.rs`(`floats: HashMap<TabId, FloatWin>`; `float_tab`, `unfloat_tab`; 메인 창 이동·크기 바뀜(`on_winit_window_event` Moved/Resized)에 갇힌 창 따라 옮기고 `clamp_inside`; 떠 있는 창의 탭이 닫히면 창도 닫기), `app/src/events.rs`(`Ev::Float(TabId)`, `Ev::Unfloat(TabId)`, `Ev::FloatMoved(TabId, Rect)`), `app/ui/parts.slint`(메뉴 "떠 있는 창으로 보기"), `app/build.rs`(float.slint 컴파일)

**Interfaces:**
- Consumes: `Board::float/unfloat/raise/floats`, `clamp_inside`, `Browser::visible`
- Produces: `Browser::float_tab(&mut self, id: TabId, rect: Option<Rect>, pip: bool)`, `Browser::unfloat_tab(&mut self, id: TabId)`, `FloatWin::hwnd(&self) -> isize`, `FloatWin::set_rect_px(&self, x: i32, y: i32, w: i32, h: i32)`, `FloatWin::set_topmost(&self, on: bool)` — Task 8이 씀

- [ ] **Step 1: 실패하는 테스트** — 코어 쪽은 Task 2에서 끝남. 여기는 `app/src/float.rs` `#[cfg(test)] default_rect_is_45_percent`(페이지 영역 {0,0,1000,600} → {x:275,y:165,w:450,h:270}, 가운데).
- [ ] **Step 2: 실패 확인**
- [ ] **Step 3: 구현** — 잠든 탭을 띄우면 먼저 페이지를 만들고(지금 `create_page`) 옮긴다. 떠 있는 창을 누르면 그 탭이 active·`raise`. Slint 두 번째 창이 첫 창과 같은 이벤트 루프에서 도는지 확인한다(`FloatWindow::new()?.show()`).
- [ ] **Step 4: 통과 확인** — 테스트 + 릴리스 빌드
- [ ] **Step 5: 실앱 스모크**
  1. 메뉴로 띄우기 → 페이지 유지(다시 안 불러옴: 스크롤 위치 그대로)
  2. 머리 끌기·가장자리 크기 조절
  3. 두 개 겹치기 → 깜빡임·클릭 문제 없음
  4. 메인 창 옮기기·줄이기 → 따라오고 안에 갇힘
  5. 최소화 → 같이 숨음
  6. "원래대로" → 메인 창 탭으로 돌아옴
  7. 2분 넘게 두기 → 얼려지지 않음(영상 재생 계속)
  8. `float` 모드에서 Ctrl+Alt+\ → 떠 있는 창
  9. `float_confine` 끄고 밖으로 꺼내기
- [ ] **Step 6: 커밋** — `app: floating tab windows (reparented webviews)`

### Task 8: PIP

**Files:**
- Create: `app/src/inject/pip.js`(`window.__axnoxPip = { on(): bool, off() }`: 가장 큰 재생 중 → 없으면 가장 큰 `<video>`를 `position:fixed; inset:0; width:100vw; height:100vh; object-fit:contain; background:#000; z-index:2147483647`로, 원래 스타일은 기억해 `off`에서 되돌림. 호버 오버레이: 재생/일시정지(직접 `video.play/pause`), "탭으로 돌아가기"·닫기·끌기 영역 → `window.ipc.postMessage("pip:back" | "pip:close" | "pip:drag")`)
- Modify: `app/src/webview/windows.rs`(ipc 처리에서 `pip:` 세 가지만은 내부 페이지가 아니어도 받음 → `PageEv::Pip(String)`), `app/src/browser.rs`(`pip_tab(id)`: 스크립트 `on()` 결과가 false면 안내 문구만; true면 `float_tab(id, 기본 rect, true)` → owner 없이·`WS_EX_TOOLWINDOW`·`set_topmost(true)`·머리 숨김; `pip:drag` → 창 끌기, `pip:back` → `off()`+`unfloat_tab`+activate, `pip:close` → `off()`+`unfloat_tab`), `app/src/float.rs`(머리 없는 모드), `app/ui/parts.slint`(메뉴 "PIP로 보기"), `app/src/events.rs`(`PageEv::Pip(String)`)

**Interfaces:**
- Consumes: Task 7의 `float_tab/unfloat_tab/FloatWin`
- Produces: `Browser::pip_tab(&mut self, id: TabId)`

- [ ] **Step 1: 실패하는 테스트** — `app/src/float.rs` `pip_default_rect`(작업 영역 {0,0,1920,1040} → {x:1424,y:754,w:480,h:270}).
- [ ] **Step 2: 실패 확인**
- [ ] **Step 3: 구현** — `pip.js`는 `on()` 때만 `eval`로 넣는다(모든 페이지 시작 스크립트에 넣지 않음 — 가벼움).
- [ ] **Step 4: 통과 확인** — 테스트 + 릴리스 빌드
- [ ] **Step 5: 실앱 스모크** — YouTube·치지직(또는 다른 영상 사이트)·`<video>` 없는 페이지(안내) / 재생 끊김 없음 / 다른 앱 위에 남음 / 메인 창 최소화해도 남음 / 호버 버튼 3개 / 돌아가기 후 페이지 모양 원래대로 / PIP 중 탭 닫기 → PIP도 닫힘
- [ ] **Step 6: 커밋** — `app: picture-in-picture for any page video`

### Task 9: 설정 화면 · 복원 연결 · 배포 준비

**Files:**
- Modify: `app/pages/settings.html`, `app/pages/settings.js`, `app/src/settings_ipc.rs`("화면 나누기": 모드 3개 — 기본(2칸)·자유(칸 나누기)·자유(떠 있는 창), "떠 있는 창을 브라우저 안에 가두기"), `app/src/browser.rs`(`restore`에서 `Board::from_session`, `session`에서 `to_session`; 모드를 simple로 바꿔도 이미 있는 3칸 이상 묶음은 그대로 둠), `app/Cargo.toml` 버전 0.3.0, `docs/Releases/v0.3.0_release.md`(`## 바뀐 점`)
- 기록: `WorkList.md`, 루트 `CLAUDE.md` §7

- [ ] **Step 1: 설정 왕복 테스트** — `tests/store.rs` `split_settings_roundtrip`
- [ ] **Step 2: 구현 후 `cargo test` + 릴리스 빌드**
- [ ] **Step 3: 실앱 스모크** — 묶음 2개 + 떠 있는 창 1개 + PIP로 종료 → 재시작: 묶음·떠 있는 창 복원(잠든 채), PIP 없음 / 모드 바꾸기가 다시 시작 없이 적용
- [ ] **Step 4: 벤치** — `.claude/browser-bench.ps1` 전후 비교(나누기 안 쓸 때 차이 없어야 함)
- [ ] **Step 5: 커밋 · 기록** — `0.3.0: split view, floating windows, PIP`; WorkList 완료·CLAUDE.md 작업 기록. Craft 배포는 사용자 확인 후.
