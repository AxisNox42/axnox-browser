// Settings page: reads and writes settings through the app (IPC), no logic of its own.
// AXNOX (app.js): search engines, limits and shortcuts, from the app
const ENGINES = Object.fromEntries(AXNOX.engines.map((e) => [e.name, e.template]));
const $ = (id) => document.getElementById(id);
const TOGGLES = [["adblock", "adblock"], ["animations", "animations"], ["restore", "restore_session"], ["compact", "compact"], ["dlAsk", "download_ask"], ["floatConfine", "float_confine"], ["saveHistory", "save_history"]];
const TRACKING_NOTES = {
  none: "사이트 사이 추적을 막지 않습니다",
  basic: "알려진 해로운 추적기(암호화폐 채굴·지문 수집)만 막습니다",
  balanced: "가 보지 않은 사이트의 추적기를 막습니다. 대부분 사이트가 그대로 동작합니다",
  strict: "추적기를 최대한 막습니다. 일부 사이트가 제대로 동작하지 않을 수 있습니다",
};
function showTrackingNote() { $("trackingNote").textContent = TRACKING_NOTES[$("tracking").value]; }
let current = null;
let engineIcons = {};
const ENGINE_NAMES = [...AXNOX.engines.map((e) => [e.name, e.name]), ["custom", "직접 입력"]];

// icon from the browser's favicon cache, else the first letter
function engineIcon(v, label) {
  const span = document.createElement("span");
  span.className = "ico";
  if (engineIcons[v]) {
    span.classList.add("img");
    const img = document.createElement("img");
    img.src = engineIcons[v];
    img.alt = "";
    span.append(img);
  } else {
    span.textContent = v === "custom" ? "…" : label[0];
  }
  return span;
}

let engineValue = AXNOX.engines[0].name;
function showEngine(v) {
  engineValue = v;
  const label = ENGINE_NAMES.find(([k]) => k === v)?.[1] ?? v;
  const btn = $("engine").querySelector(".pick-btn");
  btn.querySelector(".ico").replaceWith(engineIcon(v, label));
  btn.querySelector(".nm").textContent = label;
  const list = $("engine").querySelector(".pick-list");
  list.replaceChildren(
    ...ENGINE_NAMES.map(([k, l]) => {
      const li = document.createElement("li");
      li.setAttribute("role", "option");
      li.classList.toggle("on", k === v);
      li.append(engineIcon(k, l), document.createTextNode(l));
      li.onclick = () => {
        list.hidden = true;
        pickEngine(k);
      };
      return li;
    }),
  );
}
$("engine").querySelector(".pick-btn").onclick = (e) => {
  e.stopPropagation();
  const list = $("engine").querySelector(".pick-list");
  list.hidden = !list.hidden;
};
document.addEventListener("click", () => { $("engine").querySelector(".pick-list").hidden = true; });
document.addEventListener("keydown", (e) => { if (e.key === "Escape") $("engine").querySelector(".pick-list").hidden = true; });

// window.ipc is missing only in a plain-browser preview
const send = (msg) => window.ipc?.postMessage(JSON.stringify(msg));

// the web engine card: the browser pushes this again whenever the engine's state changes
window.axnoxEngine = (e) => {
  if (!e) return;
  $("weName").textContent = e.running;
  $("weVer").textContent = e.version;
  $("weState").textContent = e.label;
  const bar = $("weBar");
  bar.hidden = !e.fallback || e.action !== "" || e.label.includes("실패");
  bar.classList.toggle("busy", e.percent == null);
  bar.querySelector("i").style.width = e.percent == null ? "" : `${e.percent}%`;
  const act = $("weAct");
  act.hidden = e.action === "";
  act.textContent = e.action === "restart" ? "다시 시작하고 바꾸기" : "다시 받기";
  act.dataset.do = e.action;
  $("weSize").textContent = e.folderBytes > 0 ? `${(e.folderBytes / 1e6).toFixed(0)}MB`
    : e.fallback ? "아직 받지 않음" : "앱 폴더에 함께 들어 있음";
};
$("weAct").onclick = (ev) => send({ cmd: "engine", do: ev.currentTarget.dataset.do });
$("weFolder").onclick = () => send({ cmd: "engine", do: "folder" });

window.axnoxSettings = (data) => {
  window.axnoxEngine(data.engine);
  current = data.settings;
  const s = current;
  const known = ENGINES[s.search.name] === s.search.template;
  engineIcons = data.engineIcons || {};
  showEngine(known ? s.search.name : "custom");
  $("customRow").hidden = known;
  $("template").value = s.search.template;
  $("tabLayout").value = s.tab_layout === "top" ? "top" : "sidebar";
  $("splitMode").value = ["tile", "float"].includes(s.split_mode) ? s.split_mode : "simple";
  $("pageTheme").value = ["light", "system"].includes(s.page_theme) ? s.page_theme : "dark";
  $("zoom").value = String(s.zoom ?? 100);
  if ($("zoom").value === "") { // a value not in the list (hand-edited file)
    const o = new Option(`${s.zoom}%`, String(s.zoom));
    $("zoom").add(o);
    $("zoom").value = String(s.zoom);
  }
  $("tracking").value = ["none", "basic", "strict"].includes(s.tracking) ? s.tracking : "balanced";
  showTrackingNote();
  $("sideWidth").value = s.sidebar_width ?? AXNOX.side.size;
  $("freeze").value = s.freeze_after_min;
  $("discard").value = s.discard_after_min;
  for (const [id, key] of TOGGLES) {
    $(id).classList.toggle("on", !!s[key]);
  }
  showAppIcons(data.appIcons || []);
  $("defaultState").textContent = data.isDefault
    ? "다른 앱에서 누른 링크가 Lepton로 열립니다"
    : "누르면 Windows 기본 앱 설정이 열립니다. 거기서 '기본값으로 설정'을 누르세요";
  $("makeDefault").hidden = !!data.isDefault;
  $("packDir").textContent = data.packDir || "";
  $("dlDir").textContent = (data.downloadDir || "") + (s.download_dir ? "" : " (Windows 다운로드 폴더)");
  $("dlReset").hidden = !s.download_dir;
  $("packWarnings").replaceChildren(...(data.packWarnings || []).map((w) => {
    const d = document.createElement("div");
    d.className = "warn";
    d.textContent = w;
    return d;
  }));
};

// built-in app icons, in the order of store::APP_ICONS
const APP_ICONS = [["paper", "기본"], ["dark", "검정"], ["light", "흰색"]];
function showAppIcons(urls) {
  const box = $("appIcon");
  box.replaceChildren(...APP_ICONS.map(([key, label], i) => {
    const b = document.createElement("button");
    b.setAttribute("role", "radio");
    b.setAttribute("aria-checked", String((current.app_icon || "paper") === key));
    b.title = label;
    if (urls[i]) {
      const img = document.createElement("img");
      img.src = urls[i];
      img.alt = "";
      b.append(img);
    }
    b.append(label);
    b.onclick = () => {
      current.app_icon = key;
      for (const o of box.children) o.setAttribute("aria-checked", String(o === b));
      save();
    };
    return b;
  }));
}

let flash;
function save() {
  if (!current) return;
  send({ cmd: "settings_set", value: current });
  $("saved").textContent = "· 저장됨";
  clearTimeout(flash);
  flash = setTimeout(() => ($("saved").textContent = ""), 1200);
}

$("sideWidth").onchange = (e) => {
  const n = Math.min(AXNOX.side.max, Math.max(AXNOX.side.min, Math.round(Number(e.target.value) || AXNOX.side.size)));
  e.target.value = n;
  current.sidebar_width = n;
  save();
};
$("tabLayout").onchange = (e) => {
  current.tab_layout = e.target.value;
  save();
};
$("pageTheme").onchange = (e) => { current.page_theme = e.target.value; save(); };
$("zoom").onchange = (e) => { current.zoom = Number(e.target.value) || 100; save(); };
$("tracking").onchange = (e) => { current.tracking = e.target.value; showTrackingNote(); save(); };
$("clearBtn").onclick = () => {
  const pick = { history: $("cHistory").checked, cache: $("cCache").checked, cookies: $("cCookies").checked, downloads: $("cDownloads").checked };
  if (!Object.values(pick).some(Boolean)) { $("clearMsg").textContent = "지울 것을 하나 이상 고르세요"; return; }
  $("clearBtn").disabled = true;
  $("clearMsg").className = "";
  $("clearMsg").textContent = "지우는 중…";
  send({ cmd: "clear_data", ...pick });
};
window.axnoxCleared = (ok) => {
  $("clearBtn").disabled = false;
  $("clearMsg").className = ok ? "" : "err";
  $("clearMsg").textContent = ok ? "삭제했습니다" : "일부를 지우지 못했습니다";
};
// section list: mark the section in view
const tocLinks = [...document.querySelectorAll("#toc a")];
const tocSections = [...document.querySelectorAll("main section[id]")];
function markToc() {
  // the last section whose heading has reached the top of the window; at the very
  // bottom the last one, so short final sections can be marked too
  let cur = tocSections[0];
  for (const s of tocSections) if (s.getBoundingClientRect().top <= 100) cur = s;
  if (innerHeight + scrollY >= document.documentElement.scrollHeight - 2) cur = tocSections.at(-1);
  for (const a of tocLinks) a.classList.toggle("on", a.getAttribute("href") === "#" + cur.id);
}
addEventListener("scroll", markToc, { passive: true });
addEventListener("resize", markToc);
markToc();
$("splitMode").onchange = (e) => {
  current.split_mode = e.target.value;
  save();
};
function pickEngine(v) {
  showEngine(v);
  $("customRow").hidden = v !== "custom";
  if (v === "custom") return;
  current.search = { name: v, template: ENGINES[v] };
  save();
}
$("template").onchange = (e) => {
  const t = e.target.value.trim();
  if (!t.includes("{q}")) { e.target.value = current.search.template; return; }
  current.search = { name: "직접 입력", template: t };
  save();
};
for (const [id, key] of [["freeze", "freeze_after_min"], ["discard", "discard_after_min"]]) {
  $(id).onchange = (e) => {
    const n = Math.max(1, Math.round(Number(e.target.value) || 1));
    e.target.value = n;
    current[key] = n;
    save();
  };
}
for (const [id, key] of TOGGLES) {
  $(id).onclick = () => {
    current[key] = !current[key];
    $(id).classList.toggle("on", current[key]);
    save();
  };
}
$("dlPick").onclick = () => send({ cmd: "pick_download_dir" });
$("dlReset").onclick = () => send({ cmd: "reset_download_dir" });
$("openPacks").onclick = () => send({ cmd: "open_packs" });
$("makeDefault").onclick = () => send({ cmd: "default_browser" });
$("welcome").onclick = () => { location.href = "welcome?from=settings"; };
// only the Mac version has built-in blocking; on Windows it is an extension
$("adblockRow").hidden = !/Mac/.test(navigator.platform);
$("extensions").onclick = () => { location.href = "extensions"; };
$("help").onclick = () => { location.href = "help"; };
$("news").onclick = () => { location.href = "news"; };
// back from Windows Settings: show whether it worked
window.addEventListener("focus", () => send({ cmd: "settings_get" }));
document.addEventListener("visibilitychange", () => { if (!document.hidden) send({ cmd: "settings_get" }); });

send({ cmd: "settings_get" });
