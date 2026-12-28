# Lepton → Lutra (1.3.0)

2026-12-22 · 사용자 요청. Lutra = 수달속(屬)의 학명. 같은 이름의 브라우저는 검색에서 나오지 않음.
0.8.0의 AxNox Browser → Lepton과 같은 방식으로 하고, 그때는 없던 엔진 폴더·CEF 확장을 더 챙긴다.

## 바꾸는 것

| 무엇 | 전 | 후 |
|---|---|---|
| 보이는 이름 (제목, 메뉴, 안내, 설정, 작업 관리자) | Lepton | Lutra |
| 설치 폴더의 파일 | `lepton.exe` `lepton.dll` `lepton-webview.exe` | `lutra.exe` `lutra.dll` `lutra-webview.exe` |
| 설치 파일 · 시작 메뉴 · 설치 목록 | `Lepton…` | `Lutra…` |
| 데이터 폴더 (`%APPDATA%`, `%LOCALAPPDATA%`) | `Lepton` | `Lutra` (첫 실행 때 옮김) |
| 내부 주소 | `lepton://` | `lutra://` (`lepton://`, `axnox://`도 계속 열림) |
| 기본 앱 등록 | `StartMenuInternet\Lepton` | `StartMenuInternet\Lutra` |

## 그대로 두는 것 (바꾸면 잃는 것이 있음)

- 링크 형식 id `AxNoxBrowserURL/HTML`, Mac 번들 id `com.axnox.browser`: 고른 기본 브라우저가 풀림
- 직접 추가한 확장의 id 씨앗, UI 팩 폴더 `AxNox\ui\browser`, Craft 목록의 id `browser`
- 이미 올린 엔진 `lepton-engine-…zip`과 그 주소: 받은 엔진을 다시 받지 않게
- 중복 실행 확인용 파이프·뮤텍스 이름: 켜져 있는 Lepton과도 서로 알아봄
- 코드 안에서만 쓰는 이름(크레이트 `lepton`, `LEPTON_*` 시험 변수): 진행 중인 마우스 제스처 작업(`D:\lg`)의 패치를 그대로 합칠 수 있게
- 지난 업데이트 소식·릴리스 문서의 Lepton

## 데이터 이전

- 옛 이름은 최근 것부터 `Lepton`, `AxNox Browser`. 새 폴더가 없을 때만 한 번 옮기고, 못 옮기면 옛 폴더를 그대로 쓴다.
- 엔진은 `%LOCALAPPDATA%\<이름>\Engine`에 있고 창을 만들기 전에 불러온다 → 불러오기 **전에** 폴더를 옮긴다. 안 그러면 엔진을 못 찾아 WebView2판으로 켜지고, 옛 폴더에서 불러오면 폴더가 잠겨 영영 못 옮긴다. `--data-dir`이나 `LEPTON_ENGINE_ROOT`를 준 시험 실행은 옮기지 않는다.
- CEF는 확장을 시작 때 한 번만 싣는다 → 싣기 전에 확장 폴더 주소도 새 위치로 고친다.
- 설치 프로그램은 옛 설치본(파일, 시작 메뉴, 설치 목록)을 지운다. Lepton이 켜져 있으면 바꾸지 않고 종료 코드 2.
- 작업 표시줄·바탕 화면 바로 가기는 첫 실행 때 새 exe로 돌린다.

## 다른 앱

- Craft: 설치된 `Lepton`을 Lutra의 옛 이름으로 알아보고 업데이트로 보이게. 앱 설정도 옛 폴더에서 읽음.
- Agent: 설치 위치·열린 탭을 Lutra에서 먼저, 없으면 Lepton에서 찾음.
