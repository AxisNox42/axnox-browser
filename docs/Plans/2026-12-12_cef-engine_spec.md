# 엔진 직접 싣기 (WebView2 → CEF) 조사·시제품

계기(사용자): 작업 관리자에서 Lepton을 찾으려면 "WebView"를 쳐야 함 → Zen처럼 Lepton만 나오게.
기준: **제일 가볍게 가져갈 수 있는 방법**을 실제로 재 보고 정한다.

## 왜 지금은 WebView2로 보이나
- 페이지를 그리는 프로세스가 Windows에 깔린 WebView2 런타임의 `msedgewebview2.exe`(설명 "Microsoft Edge WebView2")다.
  Microsoft 서명 파일이라 이름·설명을 못 바꾼다. 고정 버전 런타임도 exe 이름은 같다.
- Zen·Chrome·Brave는 엔진을 직접 빌드해 싣고, 모든 하위 프로세스가 자기 exe를 `--type=`으로 다시 실행한다.

## 후보
| 후보 | 이름 | 크기 | 호환성 | 판단 |
|---|---|---|---|---|
| **CEF** (Chromium Embedded Framework, `cef` 크레이트 158) | 모든 프로세스 `lepton.exe` | 압축 약 130MB | Chromium 158, 확장 OK(아래) | **채택 후보** |
| Chromium 직접 포크(Brave식) | 〃 | 비슷 | 최고 | 빌드에 디스크 100GB+·수 시간, 패치 유지가 너무 무거움 |
| Servo (0.1, 2026-04) | 〃 | 작음 | 아직 YouTube·Figma급 사이트 불충분 | 나중에 다시 보기 |
| Gecko(Zen처럼 Firefox 포크) | 〃 | 큼 | 좋음 | 임베드 API 없음, 사실상 Firefox 전체 포크 |

## 시제품 (`Axnox_Browser/proto/cef`, 커밋 안 함)
- `lepton.exe` 하나가 브라우저·렌더러·GPU·유틸리티 프로세스를 모두 맡음 → **작업 관리자·프로세스 목록이 전부 `lepton.exe`** (설명 Lepton). 확인함.
- Lepton처럼 페이지를 **우리 창의 자식 창**으로 붙임(시험 모드는 화면 밖·비활성 창).
- 실행: `--url=a|b|c --data=<폴더> [--hide-others] [--alloy]`, 빌드는 `CEF_PATH=proto/cef/cef-bin` + VS의 Ninja를 PATH에.

### 확인한 것
- **Chrome 방식**(확장 지원) 동작. 처음엔 시작 직후 `libcef.dll` 충돌 → 원인: 우리 `--disable-features`가 CEF가 스스로 끄는 기능 목록(`GlicActorUi,AutofillActorMode,LensOverlay,KillOnInvalidNavigationHeaders`)을 **덮어써서** 다시 켜짐. 기존 값에 **덧붙이면** 해결. 본 구현에서도 꼭 지킬 것.
- **확장 프로그램**: `--load-extension`으로 MV3 시험 확장 → content script·`chrome.storage`·declarativeNetRequest 차단(ERR_BLOCKED_BY_CLIENT) 모두 동작. `chrome://extensions` 있음(`chrome://extensions-support`는 없음). uBOL이 쓰는 방식 그대로라 지금의 스토어 CRX 설치 흐름을 옮길 수 있음(설치 API는 본 구현에서 확인).
- 웹 스토어 페이지는 "Chrome으로 전환" 문구 → 지금처럼 자체 버튼 주입으로 해결.

### 측정 (같은 사이트, 새 프로필, 음소거, `--disable-backgrounding-occluded-windows`, 앞 페이지 1개만 보임)
`.claude/cef-bench.ps1`, 결과 `.claude/cef-bench.csv`

| | 프로세스 | 전용 메모리 | 작업 집합 |
|---|---|---|---|
| WebView2판 Lepton, 1페이지 | 7 (lepton 1 + msedgewebview2 6) | 341MB | 604MB |
| CEF Chrome 방식, 1페이지 | 6 (전부 lepton) | 210~217MB | 436~444MB |
| CEF Chrome 방식, 5페이지 | 10 (전부 lepton) | 447~453MB | 926~931MB |
| WebView2판 Lepton, 5페이지 | — | 아직 못 잼(데스크톱 2 실행기가 사용자 데스크톱을 못 알아내 안전 거부) | — |

- WebView2 쪽엔 Lepton 화면 프로세스(약 10MB)와 디버그 포트가 포함. 그걸 빼도 1페이지에서 CEF가 약 100MB 가벼움(Edge 전용 기능이 빠진 몫으로 보임). 5페이지 비교와 Lepton의 얼리기·숨긴 탭 메모리 낮추기까지 넣은 비교는 본 구현에서 다시.

### 크기
| | 크기 |
|---|---|
| 지금 Lepton 설치 파일 | 약 6MB (`lepton.exe` 13.9MB) |
| CEF 전체 파일(풀린 상태) | 609MB 중 필요한 것만 366MB (`libcef.dll` 289MB) |
| 언어 파일 ko·en-US만 + 압축(xz) | **약 137MB** |
| + SwiftShader·Vulkan·dxcompiler 빼기 | **약 128MB** |

## 제일 가볍게 가져가는 방법 (제안)
1. **엔진과 앱을 따로 배포.** `Lepton Engine <CEF 버전>`을 한 번 받아 두고(`Build\Lepton\engine\<ver>\`), Lepton 업데이트는 지금처럼 수 MB. 엔진은 Chromium 보안 업데이트 때만 받음 → 사용자는 첫 설치 때만 약 130MB.
2. **필요한 파일만:** 언어 파일 ko·en-US(+사용자 언어), dxcompiler(WebGPU 셰이더)는 WebGPU 쓸 때만 받기, SwiftShader는 GPU 없는 PC용 예비로만.
3. **실행 중 가볍게:** 지금 WebView2에서 쓰는 장치를 CEF로 옮김 — 숨긴 탭 `was_hidden`, 얼리기는 DevTools `Page.setWebLifecycleState frozen`, 메모리 낮추기는 메모리 압력 신호, 내리기(탭 닫고 주소만 보관)는 그대로, EcoQoS는 이제 전부 `lepton.exe`라 더 쉬움, `--renderer-process-limit` 조절.
4. **보안:** 샌드박스는 반드시 켬. CEF 138+ Windows 샌드박스는 `bootstrap.exe`를 `lepton.exe`로 이름 바꾸고 앱 본체를 `lepton.dll`로 → 프로세스 이름은 그대로 Lepton.
5. **업데이트 책임:** Chromium 보안 패치가 나오면 엔진 패키지를 새로 만들어 올려야 함(대략 2~4주마다, 긴급 패치는 더 자주). `cef` 크레이트가 CEF를 빠르게 따라옴(시제품 시점 158). CI로 자동화.
6. **Mac은 WKWebView 유지**(시스템 엔진이 가볍고 이 문제 없음). Windows만 CEF.
7. **나중에(선택):** 직접 CEF 빌드로 쓰지 않는 기능을 빼 `libcef.dll`을 더 줄이기. 빌드 비용이 커서 1~6 뒤에.

## 옮길 코드 범위 (Windows)
`app/src/webview/windows.rs`(636줄)·`downloads.rs`(450)·`profile.rs`(61), `app/src/extensions.rs`, `eco.rs`, `lean.rs` — WebView2 API를 직접 쓰는 곳은 이 6개뿐. 탭·화면 나누기·떠 있는 창·PIP는 "페이지 창을 다른 창에 붙이기"만 맞추면 됨.

## 다음
- WebView2판 5페이지 측정(데스크톱 2), Lepton 얼리기 켠 상태 비교
- 본 구현 계획(`_plan.md`): 엔진 층을 trait으로 나누고 WebView2/CEF를 설정으로 고르게 한 뒤, 기능을 하나씩 옮기기
