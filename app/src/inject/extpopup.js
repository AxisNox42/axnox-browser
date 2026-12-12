// In an extension's popup: how big it wants to be, Esc, and "the current tab".
// `__TAB__` is the address of the tab on screen.
(() => {
  if (location.protocol !== "chrome-extension:" || window.top !== window) return;

  // To the engine every web view is a window of its own, so "the active tab" would be the popup
  // itself: answer with the tab the user is looking at.
  const here = __TAB__;
  // CEF runs this before the extension API is in place: patch as soon as it is (the popup's own
  // scripts run after the document starts parsing)
  const patch = () => {
    const tabs = globalThis.chrome?.tabs;
    if (!tabs?.query) return false;
    if (tabs.query.__lepton) return true;
    const query = tabs.query.bind(tabs);
    const find = async (what) => {
      if (!what?.active && !what?.highlighted) return query(what);
      const { active, highlighted, currentWindow, lastFocusedWindow, windowId, ...rest } = what;
      const all = (await query(rest)).filter((t) => !t.url?.startsWith(location.origin));
      const hit = all.find((t) => t.url === here);
      // without permission to see addresses: the one used last
      const last = all.reduce((a, t) => (!a || (t.lastAccessed ?? 0) > (a.lastAccessed ?? 0) ? t : a), null);
      const t = hit ?? last;
      return t ? [{ ...t, active: true, highlighted: true }] : [];
    };
    tabs.query = (what, cb) => {
      const r = find(what);
      if (!cb) return r;
      r.then(cb, () => cb([]));
    };
    tabs.query.__lepton = true;
    return true;
  };
  if (!patch()) {
    const mo = new MutationObserver(() => patch() && mo.disconnect());
    mo.observe(document, { childList: true, subtree: true });
    document.addEventListener("readystatechange", patch);
  }

  let last = "";
  const tell = () => {
    const d = document.documentElement;
    const b = document.body;
    if (!b) return;
    const s = getComputedStyle(b);
    const n = (v) => parseFloat(v) || 0;
    const over = (content, shown) => (content > shown ? content : 0);
    const w = Math.max(b.offsetWidth + n(s.marginLeft) + n(s.marginRight), over(d.scrollWidth, d.clientWidth));
    const h = Math.max(d.offsetHeight, b.offsetHeight, over(d.scrollHeight, d.clientHeight));
    const size = `${Math.ceil(w)},${Math.ceil(h)}`;
    if (size !== last) window.ipc?.postMessage(`ext:size:${(last = size)}`);
  };
  document.addEventListener("DOMContentLoaded", () => {
    new ResizeObserver(tell).observe(document.body);
    new MutationObserver(tell).observe(document.body, { childList: true, subtree: true });
    tell();
  });
  window.addEventListener("load", () => setTimeout(tell, 50));
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !e.defaultPrevented) window.ipc?.postMessage("ext:esc");
  });
})();
