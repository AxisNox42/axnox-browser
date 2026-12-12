# Lepton 아이콘 조사 (2026-12-12)

## 1. 다른 브라우저 아이콘

| 브라우저 | 모양 | 색 | 쓰는 은유 |
|---|---|---|---|
| Chrome | 세 조각 원 + 가운데 파란 원 | 빨강·노랑·초록·파랑 | 브랜드 원(구글 색). 100판에서 그림자를 빼고 비율을 다듬고 색을 밝게 해 작은 크기에서 더 잘 보이게 함 |
| Edge | 소용돌이 물결 | 파랑→초록 그라데이션 | 파도·움직임 |
| Firefox | 지구를 감싼 여우 | 주황→보라 그라데이션 | 마스코트 + 지구. 2026년 'Nova' 디자인과 마스코트 Kit |
| Safari | 나침반 | 파랑·흰색 | 길 찾기 |
| Brave | 사자 머리 | 주황 | 마스코트(방패 느낌) |
| Opera / Opera GX | 굵은 O 고리 | 빨강 / 검정·빨강 | 글자 |
| Vivaldi | 둥근 사각 안의 V | 빨강 | 글자 |
| Arc | 겹친 곡선 띠 | 여러 색 그라데이션, 테마로 바뀜 | 추상(호) |
| Zen · Floorp · Orion | 원·행성·나선류 | 어두운 단색·보라 | 추상 원 |
| Tor | 양파 | 보라 | 겹 보호 |
| DuckDuckGo | 오리 | 주황·빨강 | 마스코트 |

**읽은 점**
- 거의 다 **원**(지구·나침반·고리·행성)입니다. 원은 브라우저의 상징이지만 그만큼 서로 구분이 안 됩니다.
- 나머지는 **마스코트**(여우·사자·오리)나 **글자**(O·V)입니다.
- 색은 파랑 계열(Edge·Safari·Chrome 가운데)과 주황·빨강 계열(Firefox·Brave·Opera·Vivaldi·DuckDuckGo)이 대부분입니다. 보라·남색(Tor·Orion·Zen)은 비교적 적습니다. 지금 앱 색 `#6c7bff`(푸른 보라)는 파랑 무리와 조금 떨어져 있습니다.
- **원도 글자도 아닌 사각·직선 구조**를 쓰는 브라우저는 거의 없습니다. 이 빈자리를 노릴 만합니다.

## 2. 연구 자료
- **McDougall, Curry, de Bruijn (1999):** 아이콘을 평가하는 주된 특성은 **구체성·변별성·복잡도** 세 가지입니다. 사람이 느끼는 복잡도는 모양의 변화량과 가장자리 양과 가장 크게 관련됩니다(r ≈ .65).
- **McDougall, de Bruijn, Curry (2000):** 단순한 아이콘일수록 더 빠르고 정확하게 찾습니다.
- **McDougall & Isherwood (2009):** 처음에는 뜻이 바로 보이는(구체적인) 아이콘이 유리합니다. 익숙해지면 그 차이가 줄고 **변별성**이 남습니다. 매일 쓰는 앱 아이콘은 결국 "다른 것과 헷갈리지 않는가"가 중요하다는 뜻입니다.

## 3. 플랫폼 가이드
- **Windows (Microsoft Learn):**
  - 크기는 최소 16·24·32·48·256px입니다.
  - 은유는 하나(많아도 둘)로 하고 장식을 넣지 않습니다. **글자를 넣지 않습니다.**
  - 정면에서 본 평평한 층으로 그립니다.
  - 색은 아껴 쓰고 색만으로 뜻을 전하지 않습니다. 밝은·어두운 작업 표시줄 모두에서 보여야 합니다.
  - 48px 아래에서는 단순하게 줄입니다.
- **macOS (Apple HIG, Icon Composer):**
  - 배경 층 1장과 앞 층 여러 장으로 만듭니다.
  - 모서리 모양·유리 효과·그림자는 시스템이 입히므로 원본에는 넣지 않습니다.
  - 정사각 층을 SVG로 준비합니다.
- **작은 크기 요령:**
  - 흐리게 보는 '눈 가늘게 뜨기 시험'에서 모양이 남아야 합니다.
  - 얇은 선과 작은 글자는 피합니다.
  - 16px에서는 픽셀 격자에 맞춘 단순판을 따로 둡니다.

## 4. Lepton 아이콘 원칙 (위에서 정리)
1. **글자 L은 쓰지 않는다:** Windows 가이드가 글자를 넣지 말라고 합니다. 첫 시안 A(L+입자)는 버립니다.
2. **원 하나 = 입자:** 원은 '아주 가벼운 입자' 한 곳에만, 작게 씁니다. 다른 브라우저처럼 아이콘 전체를 원으로 만들지 않습니다.
3. **은유는 둘까지:** 세로 탭(이 브라우저의 기능)과 입자(이름·가벼움).
4. **직선과 사각 구조로 변별성을 만든다:** 원투성이 브라우저 무리에서 바로 구분되게 합니다.
5. **층 2장:** 단색 배경과 흰색 마크. Mac 유리 효과와 Windows 단색 모두 그대로 쓸 수 있습니다.
6. **16px 단순판을 따로 둔다:** 입자와 큰 덩어리만 남깁니다.
7. **색:** `#6c7bff`를 유지합니다(파랑·주황 무리와 구분되고 시리즈 아이콘과도 맞음). 밝은·어두운 바탕에서 모두 확인합니다.

## 출처
- [How we redesigned the Chrome icon](https://blog.google/products/chrome/how-we-redesigned-the-chrome-icon/)
- [Designing Firefox for the future](https://blog.mozilla.org/en/firefox/new-firefox-design/)
- [Is Firefox about to get a new logo (OMG! Ubuntu, 2026-03)](https://www.omgubuntu.co.uk/2026/03/is-firefox-about-to-get-a-new-logo)
- [Firefox logo (Wikipedia)](https://en.wikipedia.org/wiki/Firefox_logo)
- [Refining the Vivaldi icon library](https://vivaldi.com/?p=35331)
- [Arc browser logo](https://www.designyourway.net/blog/arc-browser-logo/)
- [Windows app icon design (Microsoft Learn)](https://learn.microsoft.com/windows/apps/design/iconography/app-icon-design)
- [Windows app icon construction (Microsoft Learn)](https://learn.microsoft.com/windows/apps/design/style/iconography/app-icon-construction)
- [Fluent 2 iconography](https://fluent2.microsoft.design/iconography)
- [Apple HIG — App icons](https://developer.apple.com/design/human-interface-guidelines/app-icons)
- [Creating your app icon using Icon Composer](https://developer.apple.com/documentation/xcode/creating-your-app-icon-using-icon-composer)
- [McDougall, Curry & de Bruijn 1999](https://eprints.bournemouth.ac.uk/10165/1/Measuring_symbol_and_icon_characteristics_mcdougall__curry_%26_debruijn_1999.pdf)
- [McDougall & Isherwood 2009](https://doi.org/10.3758/BRM.41.2.325)
- [What makes a logo work at 16×16 pixels](https://dev.to/alphashark/what-makes-a-logo-work-at-16x16-pixels-c4i)
- [Icon design (Wikipedia)](https://www.wikipedia.org/wiki/Icon_design)

## 5. 리디자인 시안 (`sheet2.png`, `r*.svg`, 단순판 `r*s.svg`)
| 시안 | 모양 | 판단 |
|---|---|---|
| **R1 · 사이드바 + 입자** | 세로 막대 하나 + 원 하나 `▌•` | **추천.** 16px에서도 또렷하고, 원투성이 브라우저 무리에서 바로 구분됨. 기능(세로 탭)과 이름(입자)을 둘 다 담음 |
| **R4 · 접히는 패널 + 입자** | R1에 반투명 페이지 칸을 더함 | 큰 크기(48px 이상, Mac 유리 효과 층)에서 R1을 풍부하게 한 판. **R1과 한 가족으로 쓰기 좋음**(작으면 R1, 크면 R4) |
| R2 · 세로 탭 + 입자 | 원 + 막대 3줄 | 흔한 '목록·문서' 아이콘처럼 보임 → 변별성 낮음 |
| R3 · 떠 있는 입자 | 원 + 아래 막대 | '사용자·프로필' 아이콘처럼 보임 → 버림 |
| (A · L + 입자) | 글자 L | Windows 가이드(글자 금지)에 어긋나서 버림 |

## 6. 입자 여러 개 시안과 색 (`sheet3.png`, `colors.png`, `p*.svg`, 2026-12-12 피드백)
사용자 요청: "대표 입자 하나 + 주변 작은 입자 여러 개". `p*.svg`의 `BG`·`FG`는 색 자리 표시(바탕·마크)입니다.

| 시안 | 모양 | 판단 |
|---|---|---|
| **P1 · 흩어진 입자** | 큰 입자가 왼쪽 아래, 작은 입자 5개가 오른쪽 위로 흩어짐 | **추천.** 무게가 한쪽에 실려 움직임이 생김. 16px 단순판(큰 것+작은 것 1개)도 같은 실루엣 |
| P2 · 따라오는 입자 | 큰 입자를 작은 입자들이 뒤따름 | 가볍게 나아가는 느낌. 혜성(Perplexity Comet)과 닮을 위험 |
| P3 · 둘러싼 입자 | 큰 입자 가운데, 주변에 불규칙하게 | 안정적이지만 원자·궤도 느낌에 가까움 |
| P4 · 사이드바 + 입자들 | R1에 작은 입자 둘 | 기능은 드러나나 큰 크기에서 복잡함 |

**색이 겹치는가 — 네, 조금 겹칩니다.**
- `#6c7bff`는 파랑 무리(Chrome `#4285f4`·Safari·Edge)와 Firefox 보라(`#9059ff`) **사이**에 있습니다. 작업 표시줄에서 둘 중 하나로 읽힙니다.
- 원(입자) 모양까지 더하면 파란 원 브라우저들과 더 헷갈립니다.
- 후보 비교(어두운·밝은 작업 표시줄):
  - **민트 `#2fd3a0` + 짙은 녹색 마크 `#0d2a22` (추천):** 브라우저 중에 단색 초록 계열이 없어 가장 잘 구분됩니다. 시리즈 앱 색(코랄·분홍·바이올렛·노랑·하늘·라임)과도 겹치지 않습니다. '가볍고 깨끗한' 느낌과도 맞습니다.
  - 청록 `#17b8c4`: Edge 파랑-초록과 가깝습니다.
  - 잉크 `#17181c`: 어두운 작업 표시줄에서 타일이 사라집니다.
  - 종이 `#f4f1ea`: 밝은 작업 표시줄에서 타일이 사라집니다.
  - 앰버 `#ffb229`: Firefox·Brave 주황, 그리고 Storage 노랑과 가깝습니다.

## 7. 종이 + 남색 P1 테두리 다듬기 (`edges.png`, `e0~e5.svg`, 2026-12-12 피드백)
사용자가 고른 색: 종이 `#f4f1ea` 바탕 + 남색 `#3b46c9` 입자. 이 조합은 밝은 작업 표시줄에서 타일이 사라지는 게 문제라 테두리만 다듬었습니다.

| 변형 | 판단 |
|---|---|
| E0 테두리 없음 | 밝은 바탕에서 타일이 사라짐 |
| E1 회색 테두리 `#c9c2b2` | 조용하고 깔끔. 밝은 바탕에서 보이지만 24px 이하에선 약함 |
| **E2 남색 얇은 테두리 `#3b46c9`** | **추천.** 입자와 같은 색이라 한 덩어리로 보이고, 어두운·밝은·흰 바탕 모두에서 16px까지 또렷함 |
| E3 남색 굵은 테(액자) | 테가 마크보다 강해 무거움 |
| E4 아래 그림자 테 | 입체 표현이라 Windows 평면 가이드와 어긋남 |
| E5 두 겹 선 | 선이 많아 작은 크기에서 지저분함 |

색 판단 갱신: 종이 바탕은 다른 브라우저(파랑·주황·빨강·보라 단색)에 없어 민트처럼 잘 구분됩니다. 남색 테두리가 바탕 문제를 해결합니다.
