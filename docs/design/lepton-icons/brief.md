# Lepton 아이콘 방향 (2026-12-12)

ChatGPT·Canva 같은 디자인 AI에 넘기기 위한 간단한 방향입니다. 최종 그림은 그쪽에서 만듭니다.

## 느낌
- **이름:** Lepton — 그리스어 *leptos*(가볍다·얇다), 물리학의 아주 가벼운 입자
- **한 줄:** "아주 작고 가벼운 입자 하나" + "왼쪽 세로 탭 사이드바"
- **키워드:** 가벼움, 작음, 단정함, 조용함, 기하학
- **피할 것:** 지구본·나침반(흔한 브라우저 표현), 궤도·원자 모형, 그라데이션, 곡선 많은 장식, 진입 금지 표지처럼 보이는 원+가로줄, 글자

## 형태 (2026-12-12 갱신: 입자 여러 개)
- 기본안 **P1 · 흩어진 입자**: 큰 원(대표 입자) 하나가 왼쪽 아래, 크기가 점점 작고 옅은 원 4~5개가 오른쪽 위로 흩어짐. 궤도·고리·연결선 없이 원만, 글자 없음
- 16·24px 단순판: 큰 원 + 작은 원 1개만
- 이전안 R1(사이드바 + 입자)은 보조 후보 — 근거는 `research.md`

## 색 (2026-12-12 갱신: 사용자 선택)
- 바탕 **종이 `#f4f1ea`**, 입자 **남색 `#3b46c9`**(작은 입자는 같은 색을 옅게)
- 타일 가장자리에 **남색 얇은 테두리**(1024 기준 약 40, 입자와 같은 색) — 밝은 작업 표시줄에서 타일이 사라지지 않게(`edges.png`의 E2)
- 어두운(`#202020`)·밝은(`#f3f3f3`)·흰 바탕 모두에서 보일 것

## 결과물
- 1024×1024 PNG(투명 바탕) 또는 SVG 하나 → `app/icons/icon.svg`(또는 PNG)로 넣으면 `tools/render-icon.ps1`·`make-icons.ps1`이 128px·`.ico`를 만듦

## 붙여 넣을 요청문
> 브라우저 앱 아이콘을 만들어 주세요. 이름은 "Lepton"(가볍다는 뜻의 그리스어, 아주 가벼운 입자). 모서리가 둥근 정사각 타일, 따뜻한 종이색 바탕 #f4f1ea, 타일 가장자리를 따라 남색 #3b46c9 얇은 테두리. 남색 플랫 마크: 왼쪽 아래에 큰 원(대표 입자) 하나, 오른쪽 위로 점점 작아지고 옅어지는 작은 원 4~5개가 가볍게 흩어져 있음. 궤도·고리·연결선·글자·그라데이션·그림자 없이, 16px에서도 큰 원과 작은 원이 보이게 단순하게. 1024×1024, 투명 배경.

> App icon for a lightweight web browser named "Lepton" (Greek *leptos* = light; a very light particle). Rounded square tile, warm paper background #f4f1ea with a thin indigo #3b46c9 border along the tile edge. Flat indigo mark: one large circle (the main particle) at the lower left, with 4–5 smaller, increasingly faint circles scattered lightly toward the upper right. No orbits, rings, connecting lines, letters, gradients or shadows. Large and small circles must stay readable at 16px. 1024×1024, transparent background.

참고 시안: `e2.svg`(기본안)·`e2s.svg`(16·24px), 테두리 비교 `edges.png`, 입자 시안 `sheet3.png`, 색 비교 `colors.png`, 조사 `research.md`
