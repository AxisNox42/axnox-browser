// 사용 방법 (axnox://help) — 메뉴(⋯) › 사용 방법, F1, 처음 설정 › 둘러보기에서 엽니다.
// 다른 AxNox 앱의 guide-data.js 와 같은 모양({ id, title, lead, items[{ title, text, img }] }).
const HELP = [
  { id: "tabs", title: "탭과 Space", lead: "왼쪽 막대의 탭은 위쪽 Space(저장 탭)와 아래쪽 일회성 탭으로 나뉩니다.",
    items: [
      { title: "Space에 저장", text: "자주 여는 사이트는 탭을 구분선 위 <b>Space</b>로 끌어 놓으세요. 다음에 켜도 늘 그 자리에 있고, 처음 누를 때까지는 불러오지 않아 가볍습니다.", img: "guide/tour-3.webp" },
      { title: "일회성 탭", text: "구분선 아래는 잠깐 보는 탭입니다. <b>↓ 탭 정리</b>를 누르면 한꺼번에 닫히고, 닫은 탭은 {reopen}로 되살릴 수 있어요." },
      { title: "탭 메뉴", text: "탭을 오른쪽 클릭하면 Space 저장, 나란히 보기, 떠 있는 창, PIP, 닫기가 나옵니다.", img: "guide/help-tabmenu.webp" },
      { title: "Space 탭 닫기", text: "Space 탭의 X를 누르면 목록에서 빠집니다. {close-tab}는 지우지 않고 잠재웁니다. 잘못 뺐으면 {reopen}로 되살리세요." },
    ] },
  { id: "search", title: "검색과 주소", lead: "주소와 검색은 창 가운데 뜨는 검색바에서 합니다.",
    items: [
      { title: "새 탭 · 검색", text: "{new-tab}나 <b>+ 새 탭</b>을 누르면 검색바가 열립니다. 주소나 검색어를 적고 <kbd>Enter</kbd>. 전에 가 본 사이트는 자동으로 채워져요.", img: "guide/tour-2.webp" },
      { title: "지금 주소 고치기", text: "{address}·{address-2}·{address-3}는 보고 있는 페이지 주소로 검색바를 엽니다. <kbd>Esc</kbd>나 바깥을 누르면 닫혀요." },
      { title: "검색 엔진 바꾸기", text: "설정 › 검색에서 Google·Naver·DuckDuckGo·Bing 중에 고르거나 다른 검색 주소를 넣을 수 있습니다." },
      { title: "페이지 안에서 찾기", text: "<kbd>Ctrl+F</kbd> 또는 메뉴 › 찾기." },
    ] },
  { id: "split", title: "화면 나누기", lead: "두 페이지를 한 창에 나란히 띄울 수 있습니다.",
    items: [
      { title: "나란히 보기", text: "탭을 페이지 가장자리로 끌어 놓거나, 탭 메뉴의 <b>오른쪽에 나란히</b>({split-right})·<b>아래에 나란히</b>({split-down})를 고르세요. 가운데 경계선을 끌면 비율이 바뀝니다.", img: "guide/tour-4.webp" },
      { title: "듀얼탭", text: "탭 메뉴나 ⋯ 메뉴의 <b>듀얼탭으로 보기</b>를 고르면, 앞 칸에서 누른 링크가 옆 칸에 열립니다. 목록을 그대로 둔 채 글을 하나씩 볼 때 편합니다. 가운데 경계선에 마우스를 대면 자리 바꾸기, 연결 켜기·끄기, 나누기 풀기 버튼이 나옵니다." },
      { title: "다시 합치기", text: "나뉜 칸의 탭을 닫거나 {ungroup}로 묶음을 풉니다." },
      { title: "더 많이 나누기", text: "설정 › 화면 나누기에서 <b>자유</b>로 바꾸면 최대 6칸까지 나누거나 떠 있는 창처럼 자유롭게 놓을 수 있어요." },
    ] },
  { id: "float", title: "떠 있는 창 · PIP",
    items: [
      { title: "떠 있는 창", text: "탭 메뉴 › <b>떠 있는 창으로 보기</b>. 페이지가 작은 창으로 떨어져 나와 다른 탭을 보면서 같이 볼 수 있습니다. 기본은 브라우저 창 안에서만 움직여요(설정에서 바꿈)." },
      { title: "영상 PIP", text: "영상이 있는 탭에서 {pip} 또는 탭 메뉴 › <b>PIP로 보기</b>. 영상만 작은 창으로 다른 프로그램 위에 떠 있습니다." },
    ] },
  { id: "look", title: "막대 모양 · 컴팩트", lead: "탭 위치와 막대 크기는 언제든 바꿀 수 있습니다.",
    items: [
      { title: "컴팩트 모드", text: "{compact} 또는 메뉴 › 컴팩트 모드. 막대를 숨겨 페이지를 넓게 쓰고, 창 왼쪽 끝에 마우스를 대면 탭 패널이 미끄러져 나옵니다.", img: "guide/tour-5.webp" },
      { title: "탭을 위로", text: "메뉴 › <b>탭을 위로</b>를 누르면 익숙한 가로 탭이 됩니다. 다시 누르면 옆 막대로 돌아와요." },
      { title: "사이드바 너비", text: `막대 가장자리를 끌어 ${AXNOX.side.min}~${AXNOX.side.max}px로 맞춥니다. ${AXNOX.side.min}보다 좁게 끌면 떠 있는 패널이 됩니다.` },
      { title: "전체 화면", text: "{fullscreen}로 막대까지 숨기고, 한 번 더 누르면 돌아옵니다." },
    ] },
  { id: "menu", title: "메뉴와 다운로드",
    items: [
      { title: "메뉴(⋯)", text: "막대 맨 위 <b>⋯</b>에 새 탭, 다운로드, 찾기, 모양, 설정, 사용 방법이 모여 있습니다. 사이드바 빈 곳을 오른쪽 클릭해도 열립니다.", img: "guide/help-menu.webp" },
      { title: "다운로드", text: "받기가 시작되면 막대에 진행이 보이고 {downloads}로 목록이 열립니다. 일시정지·계속·취소·폴더에서 보기를 할 수 있어요. 저장 위치는 설정 › 다운로드에서 정합니다." },
    ] },
  { id: "extensions", title: "확장 프로그램", lead: "광고 차단, 다크 모드 같은 기능을 더합니다. (Windows)",
    items: [
      { title: "추가하기", text: "메뉴 › <b>확장 프로그램</b>에서 <b>웹 스토어 열기</b>를 누르고, 원하는 확장에서 <b>Lutra에 추가</b>를 누르세요. 추천 목록에서 바로 추가해도 됩니다. 무엇을 할 수 있는 확장인지 먼저 보여 주고, 확인하면 설치됩니다." },
      { title: "쓰기", text: "하나라도 켜면 막대에 퍼즐 버튼이 생깁니다. 누르면 목록이 나오고, 고르면 그 확장의 작은 창이 열려요." },
      { title: "다른 확장", text: "Chrome·Edge용 .zip이나 .crx 파일이 있으면 <b>내 파일로 추가</b>로 넣을 수 있습니다. 믿을 수 있는 곳에서 받은 파일만 쓰세요." },
    ] },
  { id: "light", title: "가볍게 쓰기", lead: "보지 않는 탭은 알아서 쉬게 해서 메모리를 아낍니다.",
    items: [
      { title: "얼리기와 내리기", text: "안 보는 탭은 잠시 뒤 <b>얼리고</b>(스크립트 멈춤), 더 지나면 <b>내려서</b>(페이지를 닫고 제목만 남김) 메모리를 돌려받습니다. 탭을 다시 누르면 보던 곳부터 다시 열려요." },
      { title: "메모리 한도", text: "Lutra 전체가 한도(처음엔 300MB)보다 많이 쓰면 오래 안 본 탭부터 시간이 안 됐어도 내립니다. 방금 본 탭은 1분 동안 그대로 둡니다. 설정 › 가볍게에서 한도를 바꾸거나 끌 수 있어요." },
      { title: "밝은 사이트도 어둡게", text: "설정 › 사이트 보기 › 웹페이지 색에서 고르면 다크 모드가 없는 사이트도 Lutra가 어둡게 바꿉니다. 확장 프로그램보다 메모리를 적게 씁니다. 원래 색으로 보고 싶은 사이트는 페이지를 오른쪽 클릭해 \"이 사이트는 어둡게 바꾸지 않기\"를 고르세요." },
      { title: "건드리지 않는 탭", text: "소리가 나는 탭, 입력 중인 탭, 받는 중인 탭, 나란히 보이는 칸은 얼리지 않습니다." },
      { title: "시간 바꾸기", text: "설정 › 가볍게에서 얼리기·내리기까지 걸리는 시간을 고릅니다." },
    ] },
  { id: "settings", title: "설정 · 기본 브라우저",
    items: [
      { title: "설정 열기", text: "메뉴 › 설정 또는 {settings}. 바꾸는 대로 바로 적용됩니다.", img: "guide/help-settings.webp" },
      { title: "기본 브라우저", text: "설정 › 시작 › <b>기본 브라우저로 설정</b>을 누르면 Windows 기본 앱 화면이 열립니다. 거기서 Lutra를 고르면 다른 앱의 링크가 여기서 열려요." },
      { title: "개인정보", text: "설정 › 개인정보에서 추적 방지, 방문 기록 끄기, 사용 기록 삭제를 할 수 있습니다." },
      { title: "모양 직접 바꾸기", text: "메뉴 › <b>UI 팩 폴더 열기</b>에 <code>layout.json</code>·<code>theme.json</code>을 넣으면 막대 배치와 색을 바꿀 수 있습니다. 다시 시작하면 적용돼요." },
      { title: "처음 설정 다시 보기", text: "설정 › 시작 › 처음 설정의 <b>다시 보기</b>." },
    ] },
  { id: "keys", title: "단축키",
    items: [
      { text: `<table class="keys">
        <tr><td>새 탭 · 검색</td><td>{new-tab}</td></tr>
        <tr><td>새 창 · 새 시크릿 창</td><td>{new-window} {new-private-window}</td></tr>
        <tr><td>열린 탭 검색</td><td>{search-tabs}</td></tr>
        <tr><td>탭 음소거</td><td>{mute-tab}</td></tr>
        <tr><td>지금 주소 고치기</td><td>{address} {address-2} {address-3}</td></tr>
        <tr><td>탭 닫기</td><td>{close-tab}</td></tr>
        <tr><td>닫은 탭 다시 열기</td><td>{reopen}</td></tr>
        <tr><td>다음 · 이전 탭</td><td>{next-tab} {prev-tab}</td></tr>
        <tr><td>탭 1~8번 · 마지막 탭</td><td><kbd>Ctrl+1~8</kbd> {last-tab}</td></tr>
        <tr><td>오른쪽 · 아래에 나란히</td><td>{split-right} {split-down}</td></tr>
        <tr><td>나란히 풀기</td><td>{ungroup}</td></tr>
        <tr><td>영상 PIP</td><td>{pip}</td></tr>
        <tr><td>컴팩트 모드</td><td>{compact}</td></tr>
        <tr><td>다운로드 · 방문 기록</td><td>{downloads} {history}</td></tr>
        <tr><td>찾기</td><td><kbd>Ctrl+F</kbd></td></tr>
        <tr><td>설정</td><td>{settings}</td></tr>
        <tr><td>사용 방법</td><td>{help}</td></tr>
        <tr><td>전체 화면</td><td>{fullscreen}</td></tr>
      </table>` },
    ] },
];

const IS_MAC = /Mac/.test(navigator.platform);
const nav = document.getElementById("nav");
const main = document.getElementById("main");

function show(k, push) {
  const t = HELP[k];
  for (const [n, b] of [...nav.children].entries()) b.setAttribute("aria-current", String(n === k));
  main.replaceChildren();
  const h = document.createElement("h1");
  h.textContent = t.title;
  main.append(h);
  if (t.lead) {
    const p = document.createElement("p");
    p.className = "lead";
    p.textContent = t.lead;
    main.append(p);
  }
  for (const it of t.items) {
    const sec = document.createElement("section");
    sec.className = "item";
    if (it.title) {
      const h2 = document.createElement("h2");
      h2.textContent = it.title;
      sec.append(h2);
    }
    if (it.text) {
      const d = document.createElement("div");
      d.className = "text";
      // our own text; on a Mac, Ctrl in shortcuts is Cmd
      const text = it.text.replace(/\{([a-z0-9-]+)\}/g, (_, id) => `<kbd>${AXNOX.key(id)}</kbd>`);
      d.innerHTML = IS_MAC ? text.replace(/<kbd>Ctrl\+(?!(Shift\+)?Tab)/g, "<kbd>⌘").replace(/<kbd>Alt\+/g, "<kbd>⌥") : text;
      sec.append(d);
    }
    if (it.img) {
      const f = document.createElement("figure");
      const img = document.createElement("img");
      img.src = it.img;
      img.alt = it.title || "";
      img.loading = "lazy";
      img.onerror = () => f.remove();
      f.append(img);
      sec.append(f);
    }
    main.append(sec);
  }
  main.parentElement.scrollTop = 0;
  if (push) history.replaceState(null, "", "#" + t.id);
}

HELP.forEach((t, k) => {
  const b = document.createElement("button");
  b.textContent = t.title;
  b.onclick = () => show(k, true);
  nav.append(b);
});
const start = Math.max(0, HELP.findIndex((t) => "#" + t.id === location.hash));
show(start, false);
