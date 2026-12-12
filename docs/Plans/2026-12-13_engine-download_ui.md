# 엔진 받기 — UI 구조 (2026-12-13)

전체 설계는 `2026-12-13_engine-download_spec.md`. 이 문서는 화면 쪽만: 상태 하나에서 모든 화면이 나오고,
화면은 상태를 직접 바꾸지 않고 명령만 보냄.

## 1. 원칙

1. **상태는 한 곳**: `Browser.engine: EngineUi` (Rust). 받기 작업자·IPC·화면은 이 값만 읽고 씀.
2. **화면은 계산 결과**: 상태 → 표시값은 순수 함수(코어 `src/engine_pkg.rs`의 `State::label/percent`,
   앱 `app/src/chrome.rs`의 `engine_bar(&EngineUi) -> EngineBarData`). 단위 테스트 가능.
3. **명령은 하나의 길**: 배너 버튼·설정 버튼·메뉴 모두 `Ev::EngineCmd(EngineCmd)` → `Browser::engine_cmd`.
4. **화면 갱신은 Flush 때 한 번**: 받는 중 0.5초마다 오는 진행 이벤트도 지금 규칙(`Ev::Flush`)대로 묶어서 그림.
5. **기존 알림 막대(`notice`)와 섞지 않음**: 다른 알림이 엔진 진행을 덮어쓰지 않게 엔진 배너는 따로.

## 2. 상태

```rust
// app/src/browser/engine.rs
pub struct EngineUi {
    pub running: Running,        // 지금 이 프로세스가 쓰는 엔진 (실행 중엔 안 바뀜)
    pub state: engine_pkg::State, // 받을 엔진의 상태 (WebView2판만 바뀜)
    pub hidden: bool,            // 배너 X — 상태 "종류"가 바뀌면 다시 보임
}
pub enum Running { Cef, WebView2Fallback, WebView2Dev } // Dev = 개발 빌드, 받기 안 함
pub enum EngineCmd { Retry, Restart, Hide, OpenFolder }
```

| state | 배너 글 | 진행 막대 | 버튼 | X |
|---|---|---|---|---|
| Missing (시작 직후) | Lepton 엔진을 준비하고 있습니다 | 없음 | — | ○ |
| Downloading | Lepton 엔진 받는 중 42% (55 / 130MB) · 다 받으면 더 가벼워집니다 | 42% | — | ○ |
| Verifying / Unpacking | Lepton 엔진 확인 중… / 설치 중… | 가득(흐름) | — | ○ |
| Ready | Lepton 엔진이 준비됐습니다. 다시 시작하면 바뀝니다 (로그인은 한 번 다시) | 없음 | **다시 시작** | ○ |
| Failed(이유) | Lepton 엔진을 받지 못했습니다 — 이유 · 잠시 뒤 다시 시도합니다 | 없음 | **다시 받기** | ○ |
| Running::Cef / WebView2Dev | (배너 없음) | | | |

X를 누르면 숨기고, Downloading → Ready·Failed처럼 종류가 바뀔 때 다시 나옴(진행률만 바뀌면 숨긴 채).

## 3. 화면 배치

```
┌ 제목 표시줄 ──────────────────────────────────────────────┐
│ [알림 막대 notice]  (있을 때, 기존)                          │
│ [엔진 배너]  ⬇ Lepton 엔진 받는 중 42% · …   [다시 시작] ✕   │  ← 새 EngineBanner (notice-h 높이)
│ ▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔ (2px 진행선, 배너 아래 가장자리)        │
│ 사이드바 │ 페이지                                           │
```

- `EngineBanner` (app/ui/parts.slint): 들어오는 값은 `EngineBarData { shown, text, percent(-1=없음, 101=흐름), action, }`
  하나. 콜백 `action()`, `hide()` → `Bridge.engine-action/engine-hide`.
- 전체 화면(F11)에선 숨김(알림 막대와 같음). 페이지 구멍 계산은 알림 막대처럼 레이아웃이 밀어서 해결(별도 Hole 없음).

**설정 › 엔진** (app/pages/settings.html, `시작` 위 새 section `s-engine`):

```
엔진
┌──────────────────────────────────────────────────────────┐
│ 지금 쓰는 엔진      Microsoft Edge WebView2 (임시)          │
│ Lepton 엔진 158.0.7  받는 중 42%  ▓▓▓▓▓░░░░░   [다시 받기]   │
│                      준비됨 → [다시 시작하고 바꾸기]          │
│ 엔진 폴더            352MB                    [폴더 열기]    │
└──────────────────────────────────────────────────────────┘
```

- 데이터: `settings_get` 답에 `engine: { running, label, percent, action, version, folderBytes }`,
  상태가 바뀌면 열린 설정 탭에 `window.axnoxEngine(engine)` 밀어 넣기(Flush 때, 설정 탭이 있을 때만).
- 버튼 → IPC `{cmd:"engine", do:"retry"|"restart"|"folder"}` → `EngineCmd`.

**처음 설정** (welcome 마지막 단계): `엔진` 한 줄(“더 가벼운 Lepton 엔진을 받고 있어요 42%”). 같은 `axnoxEngine` 사용.

**Lepton 정보**: 이미 있는 `엔진: …` 줄에 `Running` 이름(“Chromium 158 (Lepton 엔진)” / “Microsoft Edge WebView2 (임시)”).

**업데이트 소식**: 엔진이 바뀌는 버전 항목 “새 Lepton 엔진 — 로그인 한 번 다시”(news.json, 그림 전/후).

## 4. 흐름

```mermaid
sequenceDiagram
  participant W as 받기 작업자(스레드)
  participant B as Browser.engine
  participant U as 배너·설정 탭
  W->>B: Ev::Engine(State) (0.5초마다 진행)
  B->>B: hidden 조정(종류 바뀌면 false)
  B-->>U: Flush: set_engine_bar / axnoxEngine()
  U->>B: Ev::EngineCmd(Restart)
  B->>B: confirm_quit → shutdown → engine_fetch::restart → quit
```

## 5. 파일

| 파일 | 할 일 |
|---|---|
| `app/src/browser/engine.rs` (새) | `EngineUi`, `Running`, `engine_event`, `engine_cmd`, 설정 탭에 밀어 넣기 |
| `app/src/chrome.rs` | `engine_bar(&EngineUi) -> EngineBarData` (순수, 테스트) |
| `app/ui/bridge.slint` | `EngineBarData` 구조, `engine-bar` 속성, `engine-action/engine-hide` 콜백 |
| `app/ui/parts.slint` | `EngineBanner` 부품 |
| `app/ui/main.slint` | 알림 막대 아래에 배치 |
| `app/src/events.rs` | `Ev::Engine(State)`, `Ev::EngineCmd(EngineCmd)` |
| `app/src/settings_ipc.rs` | 답에 `engine`, `{cmd:"engine"}` 처리 |
| `app/pages/settings.html/.js`, `welcome.html/.js` | 엔진 카드·한 줄 |
| `app/src/engine_fetch.rs` | 작업자·다시 시작 (완료) |

## 6. 스모크 확인 (데스크톱 2)

배너 5상태 캡처(로컬 서버로 받기 → 확인 → 준비됨, 잘못된 해시 → 실패), X 숨김/다시 보임, 설정 카드 2판(WebView2 임시·CEF),
다시 시작 → CEF판으로 뜨고 탭 유지.
