const $ = (id) => document.getElementById(id);
const post = (m) => window.ipc && window.ipc.postMessage(JSON.stringify(m));

function dayLabel(ts) {
  const d = new Date(ts * 1000);
  const now = new Date();
  const key = (x) => `${x.getFullYear()}-${x.getMonth()}-${x.getDate()}`;
  const yest = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
  if (key(d) === key(now)) return "오늘";
  if (key(d) === key(yest)) return "어제";
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function timeLabel(ts) {
  const d = new Date(ts * 1000);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

window.axnoxHistory = ({ items, private: priv }) => {
  const list = $("list");
  list.replaceChildren();
  $("clear").hidden = priv || !items.length;
  if (priv) {
    const p = document.createElement("p");
    p.className = "empty";
    p.textContent = "시크릿 창에서는 방문 기록을 남기지 않습니다.";
    list.append(p);
    return;
  }
  if (!items.length) {
    const p = document.createElement("p");
    p.className = "empty";
    p.textContent = $("q").value.trim() ? "검색 결과가 없습니다." : "방문 기록이 비어 있습니다.";
    list.append(p);
    return;
  }
  const groups = new Map();
  for (const it of items) {
    const g = dayLabel(it.last_at);
    if (!groups.has(g)) groups.set(g, []);
    groups.get(g).push(it);
  }
  for (const [day, rows] of groups) {
    const sec = document.createElement("section");
    sec.className = "group";
    const h2 = document.createElement("h2");
    h2.textContent = day;
    const card = document.createElement("div");
    card.className = "card";
    for (const it of rows) {
      const row = document.createElement("div");
      row.className = "row";
      const tm = document.createElement("span");
      tm.className = "time";
      tm.textContent = timeLabel(it.last_at);
      const info = document.createElement("div");
      info.className = "info";
      info.onclick = () => post({ cmd: "history_open", url: it.url });
      const title = document.createElement("div");
      title.className = "title";
      title.textContent = it.title || it.url;
      const url = document.createElement("div");
      url.className = "url";
      url.textContent = it.url;
      info.append(title, url);
      const del = document.createElement("button");
      del.className = "del";
      del.title = "삭제";
      del.textContent = "×";
      del.onclick = () => post({ cmd: "history_delete", url: it.url, q: $("q").value });
      row.append(tm, info, del);
      card.append(row);
    }
    sec.append(h2, card);
    list.append(sec);
  }
};

let timer = 0;
$("q").oninput = () => {
  clearTimeout(timer);
  timer = setTimeout(() => post({ cmd: "history_list", q: $("q").value }), 80);
};
$("clear").onclick = () => {
  if (confirm("방문 기록을 모두 지울까요?")) post({ cmd: "history_clear" });
};

post({ cmd: "history_list", q: "" });
