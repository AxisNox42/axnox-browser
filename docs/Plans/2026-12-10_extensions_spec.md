# 확장 프로그램 (0.6.0) 설계

기준(사용자): **법적으로 문제 되지 않고 쉽게 쓸 수 있는 구조.**

## 받는 곳
- Chrome 웹 스토어·Firefox 애드온은 쓰지 않는다(스토어 약관에 기대지 않음).
- **추천 목록**: 오픈소스이고 개발자가 GitHub Releases에 크로미엄용 파일을 직접 올리는 확장만. 앱에는 이름·설명·라이선스·저장소 주소만 들어 있고, "추가"를 누른 사용자 PC가 개발자의 릴리스에서 직접 받는다 → 우리가 재배포하지 않는다.
  - uBlock Origin Lite(GPL-3.0), Dark Reader(MIT), SponsorBlock(GPL-3.0), Stylus(GPL-3.0), Bitwarden(`oss-` 빌드, GPL-3.0)
- **내 파일로 추가**: 사용자가 가진 .zip/.crx.
- 화면에 "각 개발자의 작품이며 AxNox와 제휴하지 않음"을 적는다.

## 안전
- `https`·`github.com/<저장소>/releases/download/`만, GitHub가 주는 SHA-256과 다르면 설치하지 않는다.
- 압축 안의 경로가 폴더 밖이면 거절, 크기·개수 한도.
- 설치 전에 확장이 요구하는 권한을 우리말로 보여 주고 확인받는다. 업데이트도 같다.
- 백그라운드 통신 없음: 업데이트 확인은 확장 화면을 열 때만.

## 구조
| 곳 | 맡는 일 |
|---|---|
| `src/extensions.rs` (코어) | 추천 목록, 릴리스 고르기, 매니페스트·권한 읽기, 압축 풀기, 설치 기록 |
| `app/src/extensions.rs` | WebView2 설치·켜기·삭제 (Mac은 `mac/extensions.rs`, 아직 미지원) |
| `app/src/fetch.rs` | 내려받기 (OS의 `curl`, 별도 스레드) |
| `app/src/browser/extensions.rs` | 흐름과 상태, 팝업 |
| `app/pages/extensions.*` | `axnox://extensions` 화면 |
| `parts.slint`·`main.slint` | 막대 버튼 → 확장 목록 → 팝업 |

- 매니페스트에 `key`가 없으면 넣어 확장 ID를 고정한다(업데이트해도 확장 설정이 남음).
- 팝업은 웹뷰를 하나 더 띄워 `chrome-extension://<id>/<popup>`을 연다. 닫으면 없앤다(메모리).
- 내장 uBOL(`adblock.rs`)은 Windows에서 걷어 내고 추천 목록으로 대신한다.

## 2026-12-11 변경: Chrome 웹 스토어 사용 (0.6.1)

사용자 결정으로 "스토어 없음"을 뒤집음. GitHub 받기는 없애고 추천 목록도 스토어 id로.
- `chromewebstore.google.com/detail/…` 페이지에 자체 버튼(`app/src/inject/webstore.js`). 페이지는 "추가"만 알리고, 어떤 확장인지는 앱이 그 페이지의 주소로 판단, 확인 창은 `axnox://extensions`에서.
- `clients2.google.com/service/update2/crx?response=updatecheck` → 버전·주소·SHA-256. 파일은 `clients2.googleusercontent.com/crx/blobs/`만.
- CRX3 헤더의 공개 키가 스토어 id를 만드는지 보고 manifest `key`로 넣음(스토어와 같은 id). `_metadata` 삭제. CRX 서명 자체는 검사하지 않음(HTTPS + SHA-256).
- 남은 위험: Chrome 밖에서 스토어를 이렇게 쓰는 것은 Google이 공식으로 지원하지 않음 — 약관상 허용이 분명하지 않고 언제든 막힐 수 있음.
