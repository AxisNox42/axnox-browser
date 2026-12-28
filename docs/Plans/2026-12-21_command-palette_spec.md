# 명령 팔레트 (`Ctrl+K`) 설계

작성일: 2026-12-21  
대상: `Axnox_Browser` (Lepton)

## 목표
- 기존 중앙 검색바(`Overlay.cmd-open`, `app/src/browser/search.rs`)를 그대로 재사용해, 새 팝업이나 `SetWindowRgn` 변경 없이 **명령 팔레트(`Ctrl+K`)**를 추가한다.
- 열린 탭·잠든 탭·앱 명령·방문 기록을 한 입력창에서 검색하고 키보드(`↑`/`↓`/`Enter`/`Esc`)로 바로 실행한다.
- 기존 `Ctrl+T`/`Ctrl+L`(주소·검색), `Ctrl+Shift+A`(탭 검색) 동작은 그대로 유지한다.

## 동작 요약

### 단축키
- `Shortcut::Palette`: `Ctrl+K` (Mac: `Cmd+K`)
  - 열려 있는 동안 다시 누르면 입력창 포커스를 유지하고 내용을 비운다.
  - `Esc` 또는 바깥 클릭 시 닫히고, 이전 활성 페이지로 포커스를 되돌린다.

### 검색 모드 (`CmdMode`)
기존 `Browser.tab_search: bool`을 아래 enum으로 바꾼다.
- `Address { new: bool }` — `Ctrl+T`, `Ctrl+L`, `F6`, `Alt+D` (기존 동일)
- `Tabs` — `Ctrl+Shift+A` (기존 동일)
- `Palette` — `Ctrl+K` (신규)

### 검색 대상 및 우선순위 (`CmdMode::Palette`)
최대 `tuning::SUGGESTIONS`개까지 표시한다.

1. **검색어가 비어 있을 때**
   - 현재 열린/잠든 탭 (최대 4개)
   - 자주 쓰는 앱 명령 (새 탭, 컴팩트 전환, 화면 나누기, 음소거, 설정, 방문 기록 등)
2. **검색어가 있을 때**
   - `>`로 시작하면 **앱 명령만** 필터링한다.
   - 일반 검색어는 아래 순서로 점수화·병합한다.
     1. **앱 명령** (이름, 별칭/영어 키워드 매칭)
     2. **열린/잠든 탭** (제목, URL 매칭)
     3. **방문 기록** (`history.suggest(q, limit)`)
   - 중복 URL은 탭 쪽을 우선해 한 번만 표시한다.

### 포함할 앱 명령 (1차)
- 새 탭 (`new-tab`, `Ctrl+T`)
- 새 창 (`new-window`, `Ctrl+N`)
- 시크릿 창 (`new-private-window`, `Ctrl+Shift+N`)
- 현재 탭 닫기 (`close-tab`, `Ctrl+W`)
- 닫은 탭 다시 열기 (`reopen`, `Ctrl+Shift+T`)
- 탭 음소거 전환 (`mute-tab`, `Ctrl+M`)
- 컴팩트 모드 전환 (`compact`, `Ctrl+Alt+C`)
- 전체 화면 전환 (`fullscreen`, `F11`)
- 오른쪽으로 화면 나누기 (`split-right`, `Ctrl+Alt+\`)
- 아래로 화면 나누기 (`split-down`, `Ctrl+Alt+-`)
- 화면 분할 해제 (`ungroup`, `Ctrl+Alt+U`)
- 떠 있는 창(PiP) (`pip`, `Ctrl+Alt+P`)
- 다운로드 열기 (`downloads`, `Ctrl+J`)
- 방문 기록 열기 (`history`, `Ctrl+H`)
- 확장 프로그램 열기 (`extensions`)
- 설정 열기 (`settings`, `Ctrl+,`)
- 도움말 열기 (`help`, `F1`)

> 2단계(북마크), 3단계(AxNox Video 보내기 / Agent 호출), 4단계(읽기 모드) 등은 같은 명령 테이블에 항목만 추가하면 바로 노출된다.

## 모듈 및 변경 범위

### 1. Core: `src/palette.rs` (신규) + `src/lib.rs`
UI/CEF 의존 없는 순수 로직으로 작성해 단위 테스트 가능하게 둔다.
- `pub struct Command { pub id: &'static str, pub title: &'static str, pub keywords: &'static str, pub shortcut: Option<Shortcut> }`
- `pub const COMMANDS: &[Command]`
- `pub enum Entry { Command(&'static str), Tab(TabId), History(String) }`
- `pub fn query(...) -> Vec<Item>` (이름, 부제/URL, 오른쪽 힌트, 실행 토큰 `cmd:<id>` / `tab:<id>` / `url:<url>`)

### 2. 단축키: `src/keys.rs`
- `Shortcut::Palette` 추가
- `BINDINGS`에 `b("palette", Shortcut::Palette, MAIN, b'K' as u32)` 추가

### 3. 앱 로직: `app/src/browser/`
- `mod.rs`: `tab_search: bool` → `cmd_mode: CmdMode`
- `commands.rs`: `Shortcut::Palette => self.open_palette()`
- `search.rs`:
  - `open_palette()` 추가
  - `suggest()`에서 `CmdMode::Palette`일 때 `lepton::palette::query(...)` 호출
  - `command()`에서 `cmd:<id>` / `tab:<id>` / `url:<url>` 토큰 실행 분기

### 4. Slint UI: `app/ui/bridge.slint`, `app/ui/main.slint`
- `SuggestData`에 `hint: string` 필드 추가 (오른쪽 흐린 텍스트: 단축키 또는 `탭` / `잠든 탭` / `기록`)
- `Overlay`에 `cmd-placeholder: string` 추가 (`"검색하거나 주소 입력"`, `"열린 탭 검색"`, `"명령, 탭, 기록 검색…"`)
- `main.slint`: 각 추천 행 오른쪽에 `s.hint`가 비어 있지 않을 때 표시 (기존 `chrome::suggest_model`에서 기본값 `""`)

## 예외·주의사항
- **창/포커스**: 기존 `open_command`의 `p.focus_parent()`, `SEARCH_GRACE`, `START_GRACE`를 그대로 쓰므로 CEF 페이지 ↔ Slint 간 포커스 버그를 새로 만들지 않는다.
- **실행 시 닫기 순서**: `command()`가 먼저 `close_command()`로 팔레트를 닫은 뒤 명령을 실행한다. (새 탭/분할/설정 등이 팔레트 뒤에 가려지지 않도록)
- **단축키 충돌**: `Ctrl+K`는 현재 `src/keys.rs` `BINDINGS`에 없음 (충돌 없음). 단, 웹 페이지 자체에서 `Ctrl+K`를 가로채기 전에 `KeyboardHandler`가 먼저 받는지 스모크에서 확인.

## 검증 계획
1. **단위 테스트**: `src/palette.rs` — 빈 검색어, `>` 명령 전용 필터, 한글/영문 키워드 매칭, 중복 URL 제거, 대소문자 무시.
2. **빌드 & 실행 확인**:
   - `cargo test` 통과
   - `Ctrl+K`로 열기 → `음소거` / `>split` / 탭 제목 입력 → `↑`/`↓` 이동 → `Enter` 실행 → `Esc` 닫기
   - 기존 `Ctrl+T`, `Ctrl+L`, `Ctrl+Shift+A` 회귀 없음 확인
