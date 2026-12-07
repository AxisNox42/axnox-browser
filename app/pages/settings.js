// Settings page: reads and writes settings through the app (IPC), no logic of its own.
const ENGINES = {
  Google: "https://www.google.com/search?q={q}",
  Naver: "https://search.naver.com/search.naver?query={q}",
  DuckDuckGo: "https://duckduckgo.com/?q={q}",
  Bing: "https://www.bing.com/search?q={q}",
};
const $ = (id) => document.getElementById(id);
let current = null;

const send = (msg) => window.ipc.postMessage(JSON.stringify(msg));

window.axnoxSettings = (data) => {
  current = data.settings;
  const s = current;
  const known = ENGINES[s.search.name] === s.search.template;
  $("engine").value = known ? s.search.name : "custom";
  $("customRow").hidden = known;
  $("template").value = s.search.template;
  $("tabLayout").value = s.tab_layout === "top" ? "top" : "sidebar";
  $("splitMode").value = ["tile", "float"].includes(s.split_mode) ? s.split_mode : "simple";
  $("sideWidth").value = s.sidebar_width ?? 260;
  $("freeze").value = s.freeze_after_min;
  $("discard").value = s.discard_after_min;
  for (const [id, key] of [["adblock", "adblock"], ["animations", "animations"], ["restore", "restore_session"], ["compact", "compact"], ["dlAsk", "download_ask"], ["floatConfine", "float_confine"]]) {
    $(id).classList.toggle("on", !!s[key]);
  }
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

let flash;
function save() {
  if (!current) return;
  send({ cmd: "settings_set", value: current });
  $("saved").textContent = "· 저장됨";
  clearTimeout(flash);
  flash = setTimeout(() => ($("saved").textContent = ""), 1200);
}

$("sideWidth").onchange = (e) => {
  const n = Math.min(480, Math.max(180, Math.round(Number(e.target.value) || 260)));
  e.target.value = n;
  current.sidebar_width = n;
  save();
};
$("tabLayout").onchange = (e) => {
  current.tab_layout = e.target.value;
  save();
};
$("splitMode").onchange = (e) => {
  current.split_mode = e.target.value;
  save();
};
$("engine").onchange = (e) => {
  const v = e.target.value;
  $("customRow").hidden = v !== "custom";
  if (v === "custom") return;
  current.search = { name: v, template: ENGINES[v] };
  save();
};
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
for (const [id, key] of [["adblock", "adblock"], ["animations", "animations"], ["restore", "restore_session"], ["compact", "compact"], ["dlAsk", "download_ask"], ["floatConfine", "float_confine"]]) {
  $(id).onclick = () => {
    current[key] = !current[key];
    $(id).classList.toggle("on", current[key]);
    save();
  };
}
$("dlPick").onclick = () => send({ cmd: "pick_download_dir" });
$("dlReset").onclick = () => send({ cmd: "reset_download_dir" });
$("openPacks").onclick = () => send({ cmd: "open_packs" });

send({ cmd: "settings_get" });
