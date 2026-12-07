# AxNox Browser (가칭) — 설계 · 2026-12-07

시리즈 마지막 앱. **1순위 가벼움, 2순위 커스터마이징.** 처음엔 Windows만, 안정되면 macOS·Linux.

## 왜
- 사이트 자체 무게는 어쩔 수 없지만, 브라우저가 기본으로 먹는 CPU·메모리(화면 그리기, 안 보는 탭, 광고)는 최대한 줄인 브라우저를 매일 쓰고 싶음.
- 그 위에 "ㅈㄴ 커스터마이징": 사이드바(슬라이드 바)·탭·주소창 위치와 구조까지 전부 설정, 시리즈 UI 팩 방식으로 공유.

## 목표 / 비목표 / 실패 조건
**목표**
- 가만히 있을 때 브라우저 프로세스 CPU ≈ 0%(60초 평균 < 0.1%), 화면은 바뀔 때만 다시 그림.
- 같은 탭 구성에서 Edge보다 총 CPU·메모리가 눈에 띄게 적음(목표 20%↓, 벤치로 확인 — 보장 아님).
- 레이아웃(사이드바·탭 줄·주소창·버튼의 위치·순서·크기)과 테마(색·글꼴·크기)를 파일로 바꾸고 UI 팩으로 공유.

**비목표** — 자체 렌더링 엔진, Chrome 웹스토어, 기기 간 동기화, 모바일, 자체 비밀번호 관리자(엔진 기본 자동 저장 사용).

**실패 조건(동작해도 실패)**
- 가만히 있어도 화면 쪽이 CPU를 계속 씀(애니메이션 루프, 폴링).
- 기능이 붙을수록 Edge보다 무거워짐.
- 보안 기능(SmartScreen 등)을 꺼서 가볍게 만듦 — 하지 않음.

## 제약
- 시리즈 표준(Tauri)의 예외 → 루트 `README.md` 예외 목록·`docs/ADR/001`에 기록.
- Claude 셸에서 실행하면 AppData가 가상화됨(CLAUDE.md §3.1) → 실앱 확인·벤치는 패키지 밖(WMI) 실행.
- 웹 UI가 아니라 브라우저 미리보기 서버로 검증 불가 → 실앱 실행 + 창 캡처(`capture-app.ps1` 방식) + 코어 단위 테스트.

## 접근 방식 (검토한 것)
| 안 | 내용 | 결과 |
|---|---|---|
| **A. 네이티브 화면 + OS 기본 웹뷰** | 화면은 Rust로 직접 그림, 탭은 WebView2 / WKWebView / WebKitGTK | **선택.** 엔진을 안 싣고(설치 수 MB), 화면이 idle CPU 0, Win·Mac에서 가장 가벼움 |
| B. 네이티브 화면 + CEF | 3개 OS 같은 Chromium | OS마다 200MB+, Mac에서 Safari 엔진보다 전력 더 씀, Chromium 보안 패치 추적 부담 |
| C. HTML 화면 + OS 웹뷰 | 지금 UI 팩(CSS) 그대로 | 화면용 웹뷰가 상시 떠 가벼움 1순위에서 짐 |
| Electron | | 화면용 Chromium이 따로 떠 가장 무거움 — 제외 |
| Chromium 포크 | | 디스크 100GB+, 빌드 수 시간, 패치 추적 — 제외 |

A의 대가: OS마다 엔진이 다름(Win Chromium, Mac·Linux WebKit), Linux(WebKitGTK) 품질이 약함 → 웹뷰 층을 갈아 끼울 수 있게 두고 Linux는 나중에 CEF도 검토.

## 구조 (사용자가 정한 것 + 내 판단)
- **[결정] A안, Windows 먼저.** macOS·Linux는 Windows판 안정 뒤.
- **[내 판단] 화면 = Slint(software 렌더러, winit 백엔드).** Wallpaper 호스트 선례, 3개 OS 지원, 바뀐 영역만 다시 그림. 테마는 Slint 글로벌 `Theme`(README §2 v2 토큰 기본값).
- **[내 판단] 웹뷰 = `wry`(Tauri 팀 독립 라이브러리)로 만들고, 가벼움 기능은 OS별 모듈에서 원본 API로.** Windows는 `WebViewExtWindows::controller()` → `webview2-com`으로 탭 얼리기·메모리 목표·프로세스 정보·확장 사용. 웹뷰는 Slint 창의 자식 창으로 본문 영역에 얹음.
- 폴더 `Axnox_Browser/`: 코어 `src/`(레이아웃·테마·탭 상태 기계·주소 해석·기록·설정 — OS 무관, 테스트 대상), 앱 `app/`(Slint 화면 `app/ui/*.slint`, 웹뷰 `app/src/webview/{mod,windows}.rs`, 가벼움 `app/src/lean/windows.rs`). Tauri 표준 트리의 `src-tauri/`·`ui/` 대신 이 구조를 ADR에 기록.

## 가벼움 (Windows 0.1.0)
1. **화면**: Slint software 렌더러, 이벤트 있을 때만 그림. 애니메이션은 짧게(≤150ms)·끌 수 있음. 타이머·폴링 없음.
2. **안 보는 탭 얼리기**: 숨긴 탭은 `MemoryUsageTargetLevel=Low` + `TrySuspend`(기본 5분 뒤). 소리 나는 탭·고정 탭·폼 입력 중인 탭은 제외.
3. **탭 내리기(discard)**: 기본 30분 안 본 탭은 웹뷰를 닫고 제목·아이콘·주소만 남김, 누르면 다시 불러옴.
4. **광고·추적 차단**: uBlock Origin Lite(MV3, 엔진 안에서 차단해 앱과 왕복 없음)를 WebView2 확장으로 내장. 안 되면 `adblock-rust` + `WebResourceRequested` 필터로 대체(벤치로 비교). 라이선스 GPLv3 — 별도 구성요소로 포함, 출처·라이선스 표기.
5. **뒤쪽 탭 효율 모드**: 숨긴 탭의 렌더러 프로세스에 EcoQoS(Storage `boost.rs` 방식), 앞으로 오면 해제.
6. **쓸데없는 엔진 기능 끄기**: `AdditionalBrowserArguments`로 보안과 무관한 것만(목록은 벤치하며 정함).
7. **벤치**: `tools/bench.ps1` — 패키지 밖 실행, 고정 탭 구성(10개 중 3개 숨김) 60초 idle·스크롤에서 브라우저+웹뷰 프로세스 트리 CPU·메모리, Edge 같은 구성과 비교 → `docs/Bench/`.

엔진 보안 업데이트는 WebView2 Evergreen이 OS와 함께 자동으로 받음(우리가 Chromium 패치를 따라갈 필요 없음).

## 커스터마이징
**파일 3개 (UI 팩 단위)** — `%APPDATA%\AxNox\ui\browser\`에 두면 내장값보다 우선(시리즈 규칙 그대로: 파일 단위 우선, `.disabled`·`AXNOX_UI_SAFE=1`이면 끔). 잘못된 파일은 무시하고 내장값 + 토스트로 알림(앱이 안 뜨는 일 없음).
- `layout.json` — 영역(top·bottom·left·right) × 막대. 막대마다 `size`, `mode`(고정·접힘·**자동 숨김 = 가장자리에 마우스 대면 슬라이드**), 부품 목록(순서대로).
  부품: `tabs`(가로/세로 자동), `address`, `back`·`forward`·`reload`, `newtab`, `panels`(패널 버튼), `spacer`, `menu`, 0.2부터 `bookmarks`·`downloads`.
- `theme.json` — v2 토큰 이름 그대로(`bg`·`s1`~`s3`·`text`~`text-3`·`brand`·`radius`·`font`·`density`).
- `keymap.json` (0.2) — 동작 이름 ↔ 단축키.

예시(세로 탭 왼쪽 자동 숨김, 위엔 주소창만):
```json
{ "version": 1,
  "top":  { "size": 40, "items": ["back","forward","reload","address","menu"] },
  "left": { "size": 240, "mode": "autohide", "items": ["tabs","spacer","panels"] } }
```
- **패널**: 사이드바의 HTML 패널(메모, 시리즈 앱 미니 등)은 열 때만 웹뷰를 띄우고 닫으면 내림(0.2).
- **공유**: 팩 = 위 파일 + `preview.png`. Hub `/v1/packs`·Craft UI 팩 탭의 앱 목록에 `browser` 추가, `axnox-ui`에 `apps/browser`(0.2).
- **편집기**: 앱 안에서 부품을 끌어 옮기는 레이아웃 편집기(0.3). 그 전까진 파일 편집 + 저장 시 바로 반영(0.2, 파일 감시).

## 버전 범위
### 0.1.0 — Windows, "매일 쓸 수 있는 가벼운 기본기"
- 창·Slint 화면, 기본 레이아웃(위 가로 탭 + 주소줄), `layout.json`·`theme.json` 읽기(시작 시).
- 탭: 새로·닫기·전환·끌어서 순서, 닫은 탭 되살리기, 고정. 새 창 요청(`NewWindowRequested`)은 새 탭으로.
- 주소창: 주소/검색 판별(기본 Google, 설정에서 변경), 방문 기록 제안(SQLite `rusqlite`).
- 탐색·전체 화면(영상 전체 화면 시 화면 숨김)·찾기(Ctrl+F)·확대·다운로드(엔진 기본 다운로드 창)·권한 요청(엔진 기본).
- 세션 복원(탭·순서·고정; 복원 탭은 누를 때까지 내린 상태).
- 가벼움 1~7 전부.
- 설정은 내부 페이지 `axnox://settings`(열 때만 웹뷰, 시리즈 v2 HTML). 새 탭 `axnox://newtab`(가벼운 정적 페이지).
- 데이터: 설정·세션 `%APPDATA%\AxNox Browser\`, 웹뷰 사용자 데이터 `%LOCALAPPDATA%\AxNox Browser\WebView2\`.
- 배포: `cargo-packager` NSIS(`/S`·`/D=` — Craft 호환), 처음엔 이 PC 패키지 밖 설치만(비공개).

### 0.2.0 — 커스텀 본격
세로 탭, 좌우 사이드바·자동 숨김 슬라이드, HTML 패널, 북마크, `keymap.json`, 파일 감시 즉시 반영, InPrivate 창, 기본 브라우저 등록, UI 팩 Hub·Craft·`axnox-ui` 연동, Craft 공개 배포 검토.

### 0.3.0 이후
레이아웃 편집기, 시리즈 연동(YouTube → Video/Sounds 보내기, 이미지 → Emote, Focus 차단 시간 사이트 막기), macOS(WKWebView, 콘텐츠 차단 규칙), Linux(WebKitGTK 우선, 부족하면 CEF).

## 빌더에게 남긴 것
- 앱 색·정식 이름(시작할 때 정함, README 앱 색 목록에 추가).
- 끌 엔진 플래그 목록, 얼리기/내리기 기본 시간 미세 조정(벤치 결과로).
- uBO Lite 확장 방식 vs `adblock-rust` — 둘 다 벤치 후 하나로.
- 키보드: 웹뷰에 포커스가 있을 때 앱 단축키는 `AcceleratorKeyPressed`로 받기.
