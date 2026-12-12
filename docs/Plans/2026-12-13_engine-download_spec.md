# Lepton 엔진 따로 받기 — 구조 설계 (2026-12-13)

결정(사용자): CEF 유지, 엔진은 GitHub 릴리스에서 따로 받기, 엔진이 없을 때는 WebView2로 대신 동작,
WebView2 → CEF 넘어갈 때 로그인은 한 번 다시, H.264는 나중에 결정.

## 1. 실행 구조

설치 폴더(`…\Lepton\`)에는 작은 파일만, 엔진(약 130MB 압축 해제 약 350MB)은 사용자 폴더에 버전별로.

```
설치 폴더                                  %LOCALAPPDATA%\Lepton\Engine\<CEF 버전>\
 lepton.exe          CEF bootstrap          libcef.dll, *.pak, icudtl.dat, v8_context_snapshot.bin,
                     (아이콘·버전은 Lepton)  d3dcompiler_47.dll, dxcompiler.dll, vk_swiftshader*, vulkan-1.dll,
 lepton.dll          앱(CEF판, DLL)          locales\, .complete (다 풀렸다는 표시, 내용 = 버전)
 chrome_elf.dll      bootstrap이 필요로 함
 lepton-webview.exe  앱(WebView2판, 대신 동작)
 THIRD-PARTY-NOTICES.txt, uninstall.exe
```

```mermaid
flowchart TD
  A[lepton.exe = bootstrap<br/>샌드박스 준비] --> B[lepton.dll RunWinMain]
  B -->|엔진 하위 프로세스 --type=| C[execute_process: 렌더러·GPU…]
  B -->|Engine\\버전\\.complete 있음| D[SetDllDirectory 엔진 폴더<br/>libcef 지연 로드 → CEF판 Lepton]
  B -->|없음| E[lepton-webview.exe 같은 인자로 실행 후 종료]
  E --> F[WebView2판 Lepton<br/>엔진 받기를 뒤에서 시작]
  F -->|받기·검증·풀기 끝| G[알림: 새 엔진 준비됨 · 다시 시작]
  G -->|다시 시작| A
```

- 한 실행 안에서 엔진은 바뀌지 않음(바꾸려면 다시 시작). 그래서 두 엔진을 한 바이너리에서 실행 중에 고르는 대신,
  **같은 소스로 두 바이너리**를 빌드: `lepton.dll`(`--features cef`), `lepton-webview.exe`(기본).
  엔진별 코드는 지금처럼 `cfg(feature = "cef")`로 나뉨. 큰 개편 없이 둘 다 유지됨.
- `libcef.dll`은 `lepton.dll`에서 지연 로드(`/DELAYLOAD:libcef.dll`). bootstrap은 `chrome_elf.dll`만 필요(시제품 확인).
- 엔진 버전은 앱 빌드에 고정(`engine.json`). 앱 업데이트가 새 CEF를 쓰면 새 버전 폴더를 받는 동안 WebView2로 동작.
  옛 버전 폴더는 새 엔진이 준비된 뒤 지움.
- 단일 실행(파이프 이름 = 데이터 폴더)은 두 바이너리가 같음 → 링크 넘기기 그대로.
- 기본 브라우저 등록·바로 가기는 늘 `lepton.exe`를 가리킴.
- 데이터: Lepton 파일(설정·탭·기록·확장 목록)은 공용. 엔진 프로필은 따로 — WebView2 `WebView2\`, CEF `CEF\`.
  처음 CEF로 넘어가면 로그인 한 번 다시(업데이트 소식에 안내).

## 2. 엔진 받기 (코어 `src/engine_pkg.rs` + 앱 `app/src/engine_fetch.rs`)

- `engine.json`(저장소, 빌드 때 포함): `{ "version": "158.0.7", "url": "https://github.com/AxisNox42/axnox-apps/releases/download/lepton-engine-158.0.7/lepton-engine-158.0.7-win-x64.zip", "sha256": "…", "size": 0 }`
- 상태: `Missing → Downloading(받은 바이트/전체) → Verifying → Unpacking → Ready` / `Failed(이유)`.
- 받기: 시스템 `curl.exe`(이미 `app/src/fetch.rs`에서 씀)로 `<엔진 루트>\<버전>.zip.part`에 이어 받기(`-C -`), 진행은 파일 크기로.
- 검증: SHA-256 일치 → zip을 `<버전>.partial\`에 풀고 → 파일 목록 확인 → `.complete` 쓰고 → `<버전>\`로 이름 바꿈(원자적).
- 실패: 3번 다시 시도(10초·1분·5분), 그래도 안 되면 알림 + 설정의 "다시 받기". 오프라인이면 다음 시작 때.
- 시험용 덮어쓰기(환경 변수): `LEPTON_ENGINE_ROOT`(엔진 루트), `LEPTON_ENGINE_URL`(로컬 서버 주소) — 실제 `%LOCALAPPDATA%`·GitHub를 안 건드리고 스모크.

## 3. 화면 (UI)

| 어디 | 무엇 | 언제 |
|---|---|---|
| 알림 막대(기존 `notice`) | "Lepton 엔진 받는 중 42% · 다 받으면 더 가볍게 바뀝니다" → "새 엔진 준비됨" + **다시 시작** 버튼 | WebView2판에서 받는 동안·끝났을 때 |
| 설정 › 엔진 (새 카드) | 지금 엔진(WebView2 임시 / Lepton 엔진 158.0.7), 상태·진행 막대, **다시 받기**, **다시 시작**, 엔진 폴더 크기 | 늘 |
| 처음 설정(`welcome`) | 마지막 단계에 "엔진을 받고 있어요" 한 줄 | 첫 실행 |
| 업데이트 소식 | "새 엔진(CEF)으로 바뀜 — 로그인 한 번 다시" | 엔진 전환 버전 |
| Lepton 정보 | 엔진 이름·버전 | 늘 |

- 진행 상황은 앱 이벤트 `Ev::Engine(EngineEv)`로 브라우저 상태에 들어가고, 알림 막대·설정 페이지(IPC `engine_state`)가 같은 상태를 보여 줌.
- "다시 시작": 세션 저장 → `lepton.exe`를 같은 데이터 폴더로 실행 → 지금 앱 종료(단일 실행 파이프가 넘겨받기 전에 닫음).

## 4. 빌드·배포

- `tools/build.ps1`: ① `cargo build -p lepton-app --release`(→ `lepton-webview.exe`로 이름) ② `--features cef`(→ `lepton.dll`, 리소스용 `lepton.exe`)
  ③ `tools/sandbox-bundle.ps1`로 bootstrap `lepton.exe`(아이콘·버전 교체) + `chrome_elf.dll` ④ NSIS 설치 파일.
- `tools/engine-pack.ps1`: CEF 배포 폴더 → 엔진 zip + `engine.json`(sha256·size). 릴리스 올리기는 사용자 확인 뒤 `gh release`.
- Craft 배포(`publish.ps1`)는 설치 파일만 — 엔진은 앱이 받음.

## 5. 스모크 (데스크톱 2, 화면 전환 없음)

`.claude/lepton-smoke.ps1`(+ `lepton-smoke.mjs`): `browser-d2.ps1`로 띄우고 CDP·PostMessage·PrintWindow로만 조작, 시나리오별 캡처·결과 표를
`<스크래치>\smoke-<날짜시각>\report.md`로. 실행기가 사용자 데스크톱을 모르면 기다렸다 다시(강제 금지), 끝나면 항상 종료·프로세스 0 확인. 음소거.

시나리오:
1. 엔진 없음 → WebView2판으로 뜸, 알림 막대 진행 → (로컬 서버에서) 받기·검증·풀기 → "다시 시작" → CEF판으로 다시 뜸, 탭·설정 유지
2. 받기 실패(잘못된 sha256·끊긴 서버) → 다시 시도 → 실패 알림·설정의 다시 받기
3. 엔진 있음 → 바로 CEF판, 샌드박스(렌더러 Untrusted)·WebGL·페이지
4. 설정 › 엔진 카드 표시(두 판 모두)
5. 기존 기능 빠른 확인: 새 탭·주소 이동·탭 닫기·찾기·다운로드·확장 팝업·업데이트 소식

## 6. 작업 나누기 (서브 에이전트)

| 묶음 | 파일 | 확인 |
|---|---|---|
| A 코어 받기 로직 | `src/engine_pkg.rs`, `tests/engine_pkg.rs`, `engine.json` | `cargo test -p lepton` |
| B 스모크 하네스 | `.claude/lepton-smoke.ps1`, `.claude/lepton-smoke.mjs` | 지금 CEF판으로 시나리오 3·5 |
| C 빌드·묶음 | `tools/engine-pack.ps1`, `tools/build.ps1`, `tools/installer.nsi` | 스크래치 폴더에 설치 파일·엔진 zip 만들기 |
| D 앱 연결(직접) | `app/src/dll.rs`, `app/src/engine_fetch.rs`, 알림·설정 카드·다시 시작 | 스모크 1~4 |
