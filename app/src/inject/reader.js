// Lutra: toggle a minimal distraction-free reader overlay for the current page.
(() => {
  const ID = "lepton-reader";
  const existing = document.getElementById(ID);
  if (existing) {
    existing.remove();
    if (document.body) document.body.style.overflow = existing.dataset.prevOverflow || "";
    return;
  }
  const root = document.querySelector("article, main, [role=main]") || document.body;
  if (!root) return;

  const dark = matchMedia && matchMedia("(prefers-color-scheme: dark)").matches;
  const overlay = document.createElement("div");
  overlay.id = ID;
  overlay.dataset.prevOverflow = document.body ? document.body.style.overflow : "";
  overlay.style.cssText = [
    "position:fixed",
    "inset:0",
    "z-index:2147483647",
    "overflow-y:auto",
    `background:${dark ? "#161618" : "#f7f5f0"}`,
    `color:${dark ? "#e8e6e3" : "#1f1e1c"}`,
    "font-family:system-ui,-apple-system,'Segoe UI','Malgun Gothic',sans-serif",
    "padding:48px 24px 80px",
    "line-height:1.75",
    "font-size:17px",
  ].join(";");

  const wrap = document.createElement("div");
  wrap.style.cssText = "max-width:720px;margin:0 auto;";

  const bar = document.createElement("div");
  bar.style.cssText = "display:flex;justify-content:space-between;align-items:center;margin-bottom:28px;font-size:13px;opacity:0.7;";
  const label = document.createElement("span");
  label.textContent = "Lutra 읽기 모드 · Esc로 닫기";
  const btn = document.createElement("button");
  btn.textContent = "닫기";
  btn.style.cssText = `cursor:pointer;padding:6px 12px;border-radius:6px;border:1px solid ${dark ? "#3a3a40" : "#d0cdc6"};background:transparent;color:inherit;font:inherit;`;
  const close = () => {
    overlay.remove();
    if (document.body) document.body.style.overflow = overlay.dataset.prevOverflow || "";
    removeEventListener("keydown", onKey, true);
  };
  const onKey = (e) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      close();
    }
  };
  btn.addEventListener("click", close);
  addEventListener("keydown", onKey, true);
  bar.append(label, btn);
  wrap.append(bar);

  const titleText = (document.querySelector("h1")?.textContent || document.title || "").trim();
  if (titleText) {
    const h = document.createElement("h1");
    h.textContent = titleText;
    h.style.cssText = "font-size:28px;line-height:1.3;margin:0 0 24px;font-weight:700;";
    wrap.append(h);
  }

  const blocks = root.querySelectorAll("h2, h3, p, li, blockquote, pre");
  let count = 0;
  for (const el of blocks) {
    if (el.closest("nav, header, footer, aside, [hidden]")) continue;
    const text = (el.textContent || "").trim();
    if (text.length < (el.tagName === "P" ? 20 : 2)) continue;
    const node = document.createElement(el.tagName.toLowerCase());
    node.textContent = text;
    if (el.tagName === "H2") node.style.cssText = "font-size:21px;margin:28px 0 12px;font-weight:650;";
    else if (el.tagName === "H3") node.style.cssText = "font-size:18px;margin:22px 0 10px;font-weight:650;";
    else if (el.tagName === "BLOCKQUOTE") node.style.cssText = `margin:16px 0;padding-left:16px;border-left:3px solid ${dark ? "#555" : "#bbb"};opacity:0.9;`;
    else if (el.tagName === "PRE") node.style.cssText = `padding:12px 14px;border-radius:8px;overflow-x:auto;font-size:14px;background:${dark ? "#222226" : "#ece9e2"};`;
    else node.style.cssText = "margin:0 0 14px;";
    wrap.append(node);
    count++;
  }
  if (count === 0) {
    const p = document.createElement("p");
    p.textContent = "이 페이지에서 추출할 본문을 찾지 못했습니다.";
    wrap.append(p);
  }

  overlay.append(wrap);
  if (document.body) {
    document.body.style.overflow = "hidden";
    document.body.append(overlay);
  }
})();
