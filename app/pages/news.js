// The update news: pages/news.json (newest first), with before/after pictures for fixes.
const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};

function shot(src, kind) {
  const f = el("figure");
  f.append(el("figcaption", kind));
  const img = el("img");
  img.src = src;
  img.alt = kind === "before" ? "이전 화면" : kind === "after" ? "바뀐 화면" : "화면";
  img.loading = "lazy";
  img.addEventListener("click", () => {
    const z = el("div", "zoom");
    const big = el("img");
    big.src = src;
    big.alt = img.alt;
    z.append(big);
    z.addEventListener("click", () => z.remove());
    document.body.append(z);
  });
  f.append(img);
  return f;
}

function item(it) {
  const box = el("section", `item ${it.kind}`);
  const h = el("h3");
  h.append(el("span", `tag ${it.kind}`, it.kind === "fix" ? "고침" : it.kind === "notice" ? "알림" : "새 기능"), document.createTextNode(it.title));
  box.append(h, el("p", null, it.text));
  const pics = [];
  if (it.before) pics.push(shot(it.before, "before"));
  if (it.after) pics.push(shot(it.after, it.before ? "after" : "shot"));
  if (pics.length) {
    const s = el("div", pics.length === 1 ? "shots one" : "shots");
    s.append(...pics);
    box.append(s);
  }
  return box;
}

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") document.querySelector(".zoom")?.remove();
});

fetch("news.json")
  .then((r) => r.json())
  .then((all) => {
    const list = document.getElementById("list");
    for (const v of all) {
      const sec = el("section", "ver");
      const [major, minor] = v.version.split(".").map(Number);
      const h = el("h2", null, `${major < 1 || (major === 1 && minor < 3) ? "Lepton" : "Lutra"} ${v.version}`); // renamed in 1.3.0
      h.append(el("small", null, v.date));
      sec.append(h);
      if (v.title) sec.append(el("p", "sub", v.title));
      for (const it of v.items) sec.append(item(it));
      list.append(sec);
    }
  })
  .catch(() => {
    document.getElementById("list").append(el("p", "lead", "소식을 불러오지 못했어요."));
  });
