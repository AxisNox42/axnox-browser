# 001 네이티브 화면 + OS 기본 웹뷰 (Tauri 예외)

날짜: 2026-12-07 · 상태: 채택

## 결정
- 브라우저 화면(탭 줄·주소창·막대·사이드바)은 **Rust + Slint**(software 렌더러, winit 백엔드)로 그린다.
- 탭은 **`wry`**로 OS 기본 웹뷰를 Slint 창의 자식 창으로 띄운다. Windows는 WebView2, 나중에 macOS WKWebView, Linux WebKitGTK(부족하면 CEF로 이 층만 교체).
- 가벼움 기능(얼리기·메모리 목표·EcoQoS·확장)은 OS별 모듈에서 원본 API(`webview2-com`, `windows`)로 다룬다.

## 이유
1순위가 가벼움, 2순위가 커스터마이징, 목표 OS가 3개.

| 안 | 결과 |
|---|---|
| **네이티브 화면 + OS 웹뷰** | 채택. 엔진을 안 실어 설치 수 MB, 화면은 바뀔 때만 그려 idle CPU ≈ 0 |
| 네이티브 화면 + CEF | OS마다 200MB+, Mac에서 Safari 엔진보다 전력 더 씀, Chromium 패치 추적 |
| HTML 화면 + OS 웹뷰(Tauri식) | 화면용 웹뷰가 상시 떠 가벼움에서 짐 |
| Electron | 화면용 Chromium이 따로 떠 가장 무거움 |
| Chromium 포크 | 디스크 100GB+, 빌드 수 시간, 패치 추적 |

대가: OS마다 엔진이 다르다(Win Chromium, Mac·Linux WebKit). CSS로 아무 모양이나 만드는 자유 대신 `layout.json`/`theme.json`이 허용하는 범위에서 바꾼다.

## 폴더 구조 (Tauri 표준 트리 대신)
- `src/` 코어 라이브러리(OS 코드 없음, `tests/`로 테스트)
- `app/` 실행 파일: `app/ui/*.slint` 화면, `app/src/webview/` 웹뷰, `app/src/lean/` 가벼움, `app/pages/` 내부 HTML 페이지
