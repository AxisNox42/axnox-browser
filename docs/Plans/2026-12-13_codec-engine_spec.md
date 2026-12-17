# Lepton 코덱 엔진 (H.264/AAC) — 2026-12-13

## 왜
CEF 기본 빌드(Spotify 자동 빌드)는 특허 코덱이 빠져 있어 mp4(H.264/AAC)를 못 틈.
치지직·SOOP·네이버 영상·트위치·X·인스타그램 영상과 일반 mp4 파일이 안 나옴. YouTube(VP9/AV1/Opus)는 됨.

## 결정
사용자 결정(2026-12-13): **B — 코덱을 넣어 CEF를 직접 빌드**.

- 같은 CEF 판: `158.0.7+g8900448+chromium-158.0.8127.108` (브랜치 8127, CEF 커밋 8900448).
  cef-rs(`cef-dll-sys 158.0.7`)와 ABI가 같아야 하므로 버전을 바꾸지 않음.
- GN: `is_official_build=true proprietary_codecs=true ffmpeg_branding=Chrome symbol_level=0`,
  PGO 프로필 사용(`--with-pgo-profiles`), x64, minimal 배포만.
- 엔진 버전 이름은 `158.0.7-codecs`(옛 엔진 폴더와 구분, 받은 사용자는 새로 받음).
- 배포는 지금 구조 그대로: 엔진 zip → GitHub 릴리스 `lepton-engine-158.0.7-codecs`, `engine.json` 갱신, Lepton 1.2.1.

## 빌드 환경
- 폴더 `D:\cefb`(경로 짧게 — 긴 경로 미지원), 스크립트 `tools/cef-codecs.ps1`.
- 낮은 우선순위(BelowNormal), 링크 동시 수는 GN 자동(ThinLTO). 이 PC: Ryzen 7 8845HS 16스레드, RAM 31GB, D: 여유 682GB.
- 필요(Chromium 158 `docs/windows_build_instructions.md`): **Visual Studio 2026(18.x)** C++ 데스크톱 + MFC/ATL, **Windows 11 SDK 10.0.28000.2270**, SDK Debugging Tools(설치함).
  이 PC는 VS 2022·SDK 26100뿐이라 첫 `gn gen`이 SDK 28000 경로 없음으로 실패 → 사용자 설치 필요.
- 한국어 Windows: Python 기본 cp949로 훅이 깨짐 → 스크립트가 `PYTHONUTF8=1`. 소스만 바뀌지 않으면 automate가 훅을 건너뛰어 `-Phase hooks` 추가.
- ThinLTO 공식 빌드는 `concurrent_links`를 직접 주면 GN 단언 실패 → 넣지 않음.
- VS 2026 Build Tools 18.13(MSVC 14.52, ATL/MFC, SDK 10.0.28000)을 공식 설치 프로그램으로 설치(2026-12-13). Build Tools는 `Program Files (x86)\Microsoft Visual Studio\18\BuildTools`에 깔려 Chromium이 못 찾음 → `vs2026_install`. x86 설정은 x86 디버거가 없어 실패 → `GN_OUT_CONFIGS=Release_GN_x64`.
- 한국어 Windows에서 `set_appcontainer_acls`가 icacls 출력(cp949)을 UTF-8로 읽다 실패 → Chromium `testing/scripts/common.py`의 `check_output`에 `errors='replace'`(로컬 패치, 소스를 새로 받으면 다시 필요).

## 확인
- 데스크톱 2·음소거: `MediaSource.isTypeSupported('video/mp4; codecs="avc1.42E01E, mp4a.40.2"')`,
  mp4 파일 재생, HLS(H.264) 사이트 재생, 기존 스모크(engine-missing·compact-autohide·quick).

## 특허 메모 (법률 자문 아님)
H.264(Via LA AVC): 디코더 연 10만 개까지 로열티 없음. AAC 조건과 라이선스 계약 필요 여부는 공개 배포 전 확인.
