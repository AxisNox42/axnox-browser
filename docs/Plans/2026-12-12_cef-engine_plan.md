# Lepton 엔진 CEF 이전 — 구현 계획 (2026-12-12)

조사·측정은 `2026-12-12_cef-engine_spec.md`. 여기는 실제 앱을 옮기는 순서만 적습니다.

## 방식

- 브랜치 `cef-engine`(worktree `.worktrees/browser-cef`), cargo 기능 `cef`로 켬. 기능을 끄면 지금처럼 WebView2 — 두 엔진을 나란히 빌드·비교할 수 있게.
- `app/src/webview/`의 `Page`·`Popup`·`PageMenu`·`Engine`·`shortcut`·`downloads`·`profile` 이름과 모양을 그대로 두고 안쪽만 CEF로 (`webview/cef/`). 탭·나누기·떠 있는 창 코드는 손대지 않음.
- CEF는 앱 스레드에서 돎(외부 메시지 펌프: `on_schedule_message_pump_work` → Slint 타이머 → `do_message_loop_work`, 최대 33ms 간격). 그래서 이벤트 큐·`Rc` 구조가 그대로 동작.
- 엔진 프로세스는 모두 `lepton.exe --type=…` (`main` 맨 앞 `webview::subprocess()`).
- 프로필은 `%LOCALAPPDATA%\Lepton\CEF` (WebView2 프로필과 따로).

## 옮기는 것

| WebView2 | CEF |
|---|---|
| 컨트롤러 자식 창 | `WindowInfo::set_as_child` 자식 창, `ShowWindow`·`SetWindowRgn`(구멍·둥근 모서리)·`SetParent` |
| wry 사용자 지정 프로토콜 | `https://lepton.localhost` 스킴 핸들러 → `pages::serve` |
| wry `window.ipc` + 초기화 스크립트 | 렌더러 `on_context_created`에서 `window.ipc.postMessage` → 프로세스 메시지, dirty·canvas·store 스크립트 실행 |
| `NewWindowRequested` + deferral | `on_before_popup`에서 숨긴 자식 창으로 만들고 `Popup::adopt`로 탭에 넣음 (`window.opener` 유지) |
| 소리 남 (`IsDocumentPlayingAudio`) | 페이지 스크립트 `inject/audio.js` → `audible:` |
| `TrySuspend`·메모리 Low | DevTools `Page.setWebLifecycleState frozen`·`Memory.simulatePressureNotification` |
| 렌더러별 프레임 목록 → EcoQoS | 렌더러가 자기 pid를 알림 → 화면에 없는 렌더러만 EcoQoS |
| 다운로드 이벤트 | `DownloadHandler` (저장 위치·매번 묻기·일시정지·계속·취소) |
| 프로필 확장 API | 시작 때 `--load-extension` (추가·끄기·지우기는 다시 시작하면 적용), id는 manifest `key`에서 계산 |

## 아직 (첫 단계에서 뺀 것)

- 자체 우클릭 메뉴(지금은 Chromium 기본 메뉴), 찾기 막대, 화면 캡처, 확장 팝업 버튼의 실제 확인.
- 엔진 파일 배포(설치 프로그램·따로 받는 엔진 묶음), 샌드박스(bootstrap).
- Mac은 그대로 WKWebView.

## 확인

데스크톱 2 시험 창(음소거)으로: 시작·탭 여러 개·내부 페이지(새 탭·설정)·탐색·팝업 로그인 창·다운로드·확장(uBOL) 동작, 작업 관리자에 `lepton.exe`만 보이는지, WebView2판과 같은 페이지로 메모리 비교.

## 1단계 결과 (2026-12-12)

- 확인: 페이지 표시(둥근 카드·구멍), 내부 설정 페이지와 IPC, 팝업이 탭으로(`window.opener` 유지), `window.close()`로 탭 닫힘, 다운로드 패널(시작·진행·완료), 화면에 없는 렌더러 EcoQoS, 작업 관리자 프로세스 이름 모두 `lepton.exe`.
- 같은 5페이지(`.claude/cef-bench.ps1`): CEF판 전용 메모리 425MB·작업 집합 889MB·10개 프로세스, WebView2판 515MB·893MB·11개.
- 고친 함정: Chrome 방식이 앱 인자의 주소·지난 세션으로 자기 창을 엶(`command_line_args_disabled`, `--no-startup-window`, `default_client`로 닫음) · 엔진의 "일해 줘" 요청마다 타이머를 다시 걸어 늦춰지던 펌프 · cef-rs 핸들러의 안 쓴 메서드는 0을 돌려줌(`can_download`).
- 빌드: worktree 경로가 길어 cef-dll-sys C++ 빌드가 실패 → `CARGO_TARGET_DIR=proto/cef/target`. 실행 묶음은 `run-cef/`(엔진 파일 + exe).

## 2단계 결과 (확장·우클릭 메뉴, 2026-12-12)
- 확장: `extensions.json`의 켠 항목을 시작 때 `--load-extension`으로 실음. uBOL 서비스 워커가 뜨고 광고 주소(`pagead2.googlesyndication.com`) 요청이 막힘(일반 주소는 받아짐). 목록에서 여는 확장 팝업 창은 아직 확인 못 함.
- 우클릭 메뉴: `ContextMenuHandler::run_context_menu`가 1을 돌려 Chromium 메뉴를 막고, 항목(`MenuModel`, 하위 메뉴 펼침)·대상(`ContextMenuParams`)·위치(DIP × 창 DPI)를 `PageMenu`로 앱에 넘김. 고르면 `RunContextMenuCallback::cont`, 그냥 닫으면 `cancel`.
- Chromium 명령 번호는 WebView2 항목 이름으로 바꿔(`client.rs` `command_name`) 같은 규칙(`src/ctxmenu.rs`)을 씀. 실제로 본 번호: 뒤로 33000·앞으로 33001·새로 고침 33002·소스 35002·인쇄 35003·다른 이름 저장 35004, 복사 50150·잘라내기 50151·붙여넣기 50152·모두 선택 50156·서식 없이 50157, 링크 50100~50104, 이미지 50120~50123·렌즈 50127, 동영상 50130~50141, 검사 50162, 웹 검색 50191, QR 51034, 비밀번호 가져오기 52999, 맞춤법 옵션 41xxx·50164·50168.
- 시험 창에선 메뉴 바깥 클릭 감시를 끔: 실제 마우스는 사용자 것이라 메뉴가 바로 닫혔음.

## 3단계 결과 (찾기 막대·화면 캡처, 2026-12-12)
- 찾기: Chrome 방식이라도 자식 창으로 넣은 페이지엔 찾기 막대가 없음 → Lepton이 페이지(칸) 오른쪽 위에 막대를 그림. Ctrl+F·F3은 CEF `on_pre_key_event`에서 가로챔. 입력하면 `find(text, forward, findNext=false)`, Enter/F3은 `findNext=true`, 닫으면 `stop_finding(clear_selection)`.
- 새 검색(`findNext=false`)은 하이라이트만 하고 현재 위치를 0으로 알림 → 첫 결과가 오면 한 번 다음으로 보내 1/N부터 보이게 함(빌드만, 시험 창 확인 전).
- 우클릭으로 메뉴를 열면 하이라이트가 사라짐(Chromium이 클릭 위치를 선택하며 지우는 것으로 보임).
- 캡처: `add_dev_tools_message_observer` 등록 → `Page.captureScreenshot` 보낸 메시지 번호로 응답을 찾아 base64 PNG를 풂. 등록은 응답 뒤 다음 캡처 때 놓음.

## 4단계 결과 (남은 확인, 2026-12-12)

- 찾기: 새 검색은 첫 결과가 선택된 채 "1/N". Chromium은 페이지를 클릭하면(왼쪽·오른쪽) 하이라이트를 지움 → 막대가 열린 동안만(`window.__leptonFind`) `inject/find.js`가 클릭 150ms 뒤 알리고, 앱이 `stop_finding(0)` 후 같은 글자로 다시 찾음(같은 검색은 엔진이 무시). 바로 다시 찾으면 클릭이 다시 지워서 150ms를 둠.
- 확장 팝업: 열림·크기·Esc 닫힘 확인. CEF에서는 주입 스크립트가 돌 때 `chrome.tabs`가 아직 없어 `tabs.query` 고치기가 빠졌음 → 생기는 즉시(문서 변경·readystatechange) 고침. uBOL 팝업이 지금 탭(example.com)을 보여 줌.
- 페이지 닫기: 자식 창을 `DestroyWindow`로 먼저 없애면 CEF가 최상위 창(메인 창)에 WM_CLOSE를 보내 앱 전체가 닫혔음 → 창을 숨기고 `close_browser(1)`, `DoClose`에서 앱이 닫는 페이지면 창을 없애고 1을 돌려줌.
- 추적 방지: `profile.cookie_controls_mode`는 있음·바꿀 수 있음(has/can=1)인데 SetPreference가 오류 글 없이 0을 돌려줌(페이지의 요청 컨텍스트로도 같음). DevTools `Network.setCookieControls`는 `{}` 성공이지만 example.com 안의 example.org iframe 쿠키가 그대로 저장됨. 미해결.

## 5단계 결과 (GPU·추적 방지·다운로드, 2026-12-13)

- GPU: 시작 때 GPU 프로세스가 6번 죽고(0x80000003) 페이지에 WebGL이 아예 없었음. GPU 프로세스는 정상 시작(약 130ms)하고 페이지가 그릴 면(CreateCommandBuffer)을 요청할 때 죽음. `--in-process-gpu`·`--disable-direct-composition`·`--disable-gpu-compositing`이면 정상, `--disable-gpu-sandbox`·`--use-angle=d3d11on12`는 그대로 → DirectComposition이 원인. 메인 창은 layered가 아님. 시험 창(데스크톱 2, 화면 밖에서 옮김) 때문인지 실제 화면에서도 그런지는 사용자 화면에서 시험할 수 없어 모름 → 처음엔 `--disable-direct-composition`으로 막았으나, 진짜 원인은 6단계의 매니페스트 없음(아래).
- 추적 방지: `--test-third-party-cookie-phaseout`이면 제3자 쿠키가 막힘(example.com 안 example.org iframe의 `document.cookie`가 빈 값, 첫 사이트 쿠키는 그대로). 시작 때만 줄 수 있어 설정 "엄격"은 다음 시작부터 적용(바꾸면 알림), 나머지 단계는 Chromium에 해당 기능이 없어 막지 않음.
- 다운로드: 모두 "받기가 중단됨"(이유 1, 파일 실패) → 저장 경로에 `/`·`\` 섞임(설정 `download_dir`이 `/` 경로일 때). Windows 구분자로 맞춘 뒤 완료.
- Chrome 레지스트리 확장(`HKCU\Software\Google\Chrome\Extensions`): 엔진이 읽지만 이 PC 키 2개는 값이 없어 설치 안 됨(프로필 확인). 다른 앱이 `update_url`을 넣으면 스토어에서 받아 설치될 수 있음 — 막는 스위치는 못 찾음, 위험 낮음으로 둠.
- 남은 것: H.264/AAC 코덱(결정 필요), 엔진 파일 배포·샌드박스(bootstrap).

## 6단계: 샌드박스 (bootstrap, 2026-12-13)

- CEF의 `bootstrap.exe`가 샌드박스를 켠 뒤 같은 이름의 DLL에서 `RunWinMain(hInstance, cmd, show, sandbox_info, version_info)`를 부름. 앱을 DLL로도 빌드: `app/src/dll.rs`(cdylib `lepton.dll`)가 `RunWinMain`에서 `webview::set_sandbox`로 받은 정보를 `execute_process`·`initialize`에 넘기고(`no_sandbox` 0) 평소 `main()`을 그대로 실행. 프로그램 본문은 `app/src/app_main.rs`로 옮겨 `main.rs`(exe, 샌드박스 없음 — 개발용)와 `dll.rs`가 `include!`로 같이 씀. CEF 아닌 빌드에서는 DLL이 비어 있음.
- 배포 묶음은 `tools/sandbox-bundle.ps1`: 엔진 파일 + `bootstrap.exe` → `lepton.exe`(리소스 중 아이콘 3·14·버전 16만 우리 exe 것으로 바꿈 — 그래야 작업 관리자·탐색기에 "CEF Bootstrap Application" 대신 Lepton) + `lepton.dll`.
- 시제품(`proto/cef/dist-sb`)에서 확인: 모든 프로세스가 `lepton.exe`, 렌더러·저장소 서비스는 Untrusted, GPU는 Low, 브라우저·네트워크 서비스는 Medium(Chrome과 같음), 페이지 정상. 무결성 확인 `scratchpad/integrity.ps1`.
- 함께: 앱 exe에 매니페스트가 아예 없었음(Windows 10 호환 항목이 없으면 엔진에 Windows 8로 보임) → `app/build.rs`가 Windows 10 호환·Common Controls 6 매니페스트를 넣음. 시제품으로 확인: 매니페스트 없는 exe는 GPU 프로세스 6번 죽음·WebGL 없음, 매니페스트 있는 bootstrap은 DirectComposition 켠 채 WebGL `ANGLE (AMD Radeon 780M, D3D11)` → 이게 원인. `--disable-direct-composition`은 뺌.
- 앱 샌드박스판(`run-cef-sb`, 묶음 스크립트로 만듦)을 데스크톱 2에서 실행: 페이지 정상, WebGL `ANGLE (AMD Radeon 780M, D3D11)`, GPU 죽음 0번, 렌더러·저장소 Untrusted·GPU Low. 남은 것: 설치 프로그램(`tools/build.ps1`·`installer.nsi`)을 이 묶음으로 바꾸기 — 엔진 파일 약 130MB를 설치 파일에 넣을지 따로 받을지 결정 필요.
