// First-run setup (axnox://welcome). Reads and writes the same settings as the Settings page
// through the app (IPC); every choice is saved and applied right away.
const ENGINES = AXNOX.engines.map((e) => [e.name, e.template, e.host]);
// [name, description, freeze minutes, discard minutes]
const PRESETS = [
  ["아주 가볍게", "노트북·메모리가 적을 때. 기본값", 2, 30, 300],
  ["균형", "자주 오가는 탭이 많을 때", 10, 120, 800],
  ["느긋하게", "메모리가 넉넉하고 탭을 오래 띄워 둘 때", 30, 480, 0],
];
const STEPS = 6;
// step 5: pictures of the real window (same files as axnox://help)
const TOUR = [
  ["guide/tour-1.webp", "탭은 왼쪽 막대에", "탭 제목이 잘리지 않게 옆에 세로로 놓입니다. 위쪽 Space에는 늘 남겨 둘 탭, 아래에는 잠깐 보는 탭이 모입니다."],
  ["guide/tour-2.webp", "검색은 가운데 검색바에서", AXNOX.key("new-tab") + "나 + 새 탭을 누르면 창 가운데 검색바가 열립니다. 주소나 검색어를 적고 Enter."],
  ["guide/tour-3.webp", "자주 가는 곳은 Space로", "탭을 구분선 위 Space로 끌어 놓으면 다음에 켜도 그 자리에 있습니다. 처음 누를 때까지 불러오지 않아 가볍습니다."],
  ["guide/tour-4.webp", "두 페이지를 나란히", "탭을 페이지 가장자리로 끌거나, 탭을 오른쪽 클릭 › 오른쪽에 나란히. 가운데 경계선을 끌면 비율이 바뀝니다."],
  ["guide/tour-5.webp", "컴팩트 모드로 넓게", AXNOX.key("compact") + "로 막대를 숨깁니다. 창 왼쪽 끝에 마우스를 대면 탭 패널이 나옵니다."],
];
let tourAt = 0;
function showTour(i) {
  tourAt = (i + TOUR.length) % TOUR.length;
  const [img, title, text] = TOUR[tourAt];
  const el = document.getElementById("tourImg");
  el.src = img;
  el.alt = title;
  el.style.animation = "none"; void el.offsetWidth; el.style.animation = "";
  document.getElementById("tourTitle").textContent = title;
  document.getElementById("tourText").textContent = text;
  for (const [n, d] of [...document.getElementById("tourDots").children].entries()) d.classList.toggle("on", n === tourAt);
}
const fromSettings = new URLSearchParams(location.search).get("from") === "settings";
const $ = (id) => document.getElementById(id);
// window.ipc is missing only in a plain-browser preview
const send = (msg) => window.ipc?.postMessage(JSON.stringify(msg));

// the WebView2 stand-in fetches the Lutra engine meanwhile: say so on the last step
window.axnoxEngine = (e) => {
  const line = document.getElementById("engineLine");
  if (!line || !e) return;
  line.hidden = !e.fallback;
  line.textContent = e.action === "restart"
    ? "더 가벼운 Lutra 엔진이 준비됐습니다. 설정 › 엔진이나 위쪽 막대에서 다시 시작하면 바뀝니다."
    : `더 가벼운 Lutra 엔진을 뒤에서 받고 있습니다 (${e.label}). 다 받으면 다시 시작할 때 바뀝니다.`;
};

let s = null; // current settings from the app
let icons = {};
let step = 0;

function fmt(min) {
  return min < 60 ? `${min}분` : `${min / 60}시간`;
}

function kept(f, d, m) {
  return `${fmt(f)} 뒤 얼림 · ${fmt(d)} 뒤${m ? `나 ${m}MB 넘으면` : ""} 내림`;
}

function render() {
  if (!s) return;
  // 1. layout
  for (const b of document.querySelectorAll("[data-layout]")) {
    b.classList.toggle("on", (s.tab_layout === "top" ? "top" : "sidebar") === b.dataset.layout);
  }
  for (const [id, key] of [["compact", "compact"], ["restore", "restore_session"], ["animations", "animations"]]) {
    $(id).classList.toggle("on", !!s[key]);
  }
  // 2. search
  const known = ENGINES.some(([n, t]) => n === s.search.name && t === s.search.template);
  $("engines").replaceChildren(
    ...ENGINES.map(([name, template, host]) => {
      const b = document.createElement("button");
      b.className = "opt";
      b.classList.toggle("on", known && s.search.name === name);
      const ico = document.createElement("span");
      ico.className = "ico";
      if (icons[name]) {
        ico.classList.add("img");
        const img = document.createElement("img");
        img.src = icons[name];
        img.alt = "";
        ico.append(img);
      } else {
        ico.textContent = name[0];
      }
      const grow = document.createElement("span");
      grow.className = "grow";
      grow.innerHTML = `<span class="nm"></span><span class="sub"></span>`;
      grow.firstChild.textContent = name;
      grow.lastChild.textContent = host;
      b.append(ico, grow, radio());
      b.onclick = () => set({ search: { name, template } });
      return b;
    }),
    ...(known
      ? []
      : [(() => {
          const d = document.createElement("div");
          d.className = "opt on";
          d.innerHTML = `<span class="grow"><span class="nm">직접 입력한 주소</span><span class="sub"></span></span>`;
          d.querySelector(".sub").textContent = s.search.template;
          return d;
        })()]),
  );
  // 3. memory presets
  const match = PRESETS.findIndex(([, , f, d, m]) => f === s.freeze_after_min && d === s.discard_after_min && m === (s.memory_limit_mb ?? 300));
  $("presets").replaceChildren(
    ...PRESETS.map(([name, sub, f, d, m], i) => {
      const b = document.createElement("button");
      b.className = "opt";
      b.classList.toggle("on", i === match);
      b.innerHTML = `<span class="grow"><span class="nm"></span><span class="sub"></span></span><span class="val"></span>`;
      b.querySelector(".nm").textContent = name;
      b.querySelector(".sub").textContent = sub;
      b.querySelector(".val").textContent = kept(f, d, m);
      b.prepend(radio());
      b.onclick = () => set({ freeze_after_min: f, discard_after_min: d, memory_limit_mb: m });
      return b;
    }),
    ...(match >= 0
      ? []
      : [(() => {
          const d = document.createElement("div");
          d.className = "opt on";
          d.innerHTML = `<span class="grow"><span class="nm">지금 설정</span></span><span class="val"></span>`;
          d.querySelector(".val").textContent = kept(s.freeze_after_min, s.discard_after_min, s.memory_limit_mb ?? 300);
          return d;
        })()]),
  );
}

function radio() {
  const r = document.createElement("span");
  r.className = "radio";
  return r;
}

let flash;
function set(patch) {
  if (!s) return;
  Object.assign(s, patch);
  render();
  send({ cmd: "settings_set", value: s });
  $("saved").textContent = "저장됨";
  clearTimeout(flash);
  flash = setTimeout(() => ($("saved").textContent = ""), 1200);
}

function go(i) {
  step = Math.max(0, Math.min(STEPS - 1, i));
  for (const el of document.querySelectorAll("section.step")) el.classList.toggle("on", +el.dataset.i === step);
  for (const li of document.querySelectorAll("#steps li")) {
    li.classList.toggle("on", +li.dataset.i === step);
    li.classList.toggle("done", +li.dataset.i < step);
  }
  $("bar").style.width = `${((step + 1) / STEPS) * 100}%`;
  $("count").textContent = `${step + 1} / ${STEPS}`;
  $("prev").hidden = step === 0;
  $("next").textContent = step === STEPS - 1 ? (fromSettings ? "설정으로 돌아가기" : "시작하기") : "다음";
  if (step === 3) send({ cmd: "settings_get" }); // default browser state may have changed
}

function finish() {
  send({ cmd: "welcome_done", close: !fromSettings });
  if (fromSettings) location.href = "settings";
}

window.axnoxSettings = (data) => {
  window.axnoxEngine(data.engine);
  s = data.settings;
  icons = data.engineIcons || {};
  $("defDot").classList.toggle("ok", !!data.isDefault);
  $("defState").textContent = data.isDefault
    ? "이미 기본 브라우저입니다. 다른 앱의 링크가 여기서 열립니다"
    : "아직 기본 브라우저가 아닙니다";
  $("makeDefault").hidden = !!data.isDefault;
  render();
};

for (const b of document.querySelectorAll("[data-layout]")) b.onclick = () => set({ tab_layout: b.dataset.layout });
for (const [id, key] of [["compact", "compact"], ["restore", "restore_session"], ["animations", "animations"]]) {
  $(id).onclick = () => set({ [key]: !s[key] });
}
for (const li of document.querySelectorAll("#steps li")) li.onclick = () => go(+li.dataset.i);
$("prev").onclick = () => go(step - 1);
$("next").onclick = () => (step === STEPS - 1 ? finish() : go(step + 1));
$("skip").onclick = finish;
for (const [n] of TOUR.entries()) {
  const d = document.createElement("button");
  d.setAttribute("aria-label", `${n + 1}번째 그림`);
  d.onclick = () => showTour(n);
  $("tourDots").append(d);
}
$("tourPrev").onclick = () => showTour(tourAt - 1);
$("tourNext").onclick = () => showTour(tourAt + 1);
showTour(0);
$("skip").textContent = fromSettings ? "설정으로 돌아가기" : "건너뛰기";
$("makeDefault").onclick = () => send({ cmd: "default_browser" });
// back from Windows Settings: show whether it worked
window.addEventListener("focus", () => send({ cmd: "settings_get" }));
document.addEventListener("visibilitychange", () => { if (!document.hidden) send({ cmd: "settings_get" }); });
document.addEventListener("keydown", (e) => {
  if (e.target.closest("input, textarea")) return;
  if (e.key === "ArrowRight") go(step + 1);
  if (e.key === "ArrowLeft") go(step - 1);
});

go(0);
send({ cmd: "settings_get" });
