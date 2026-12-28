// Lutra: tell the app when a form has unsent input, so the tab is never put to sleep.
(() => {
  if (window.top !== window) return;
  let dirty = false;
  const send = (v) => {
    if (v === dirty || !window.ipc) return;
    dirty = v;
    window.ipc.postMessage(v ? "dirty:1" : "dirty:0");
  };
  addEventListener("input", (e) => {
    const t = e.target;
    if (t && (t.tagName === "TEXTAREA" || t.tagName === "INPUT" || t.isContentEditable)) {
      if (t.type === "search" || t.type === "checkbox" || t.type === "radio") return;
      send(true);
    }
  }, true);
  addEventListener("submit", () => send(false), true);
  addEventListener("pagehide", () => send(false));
})();
// Lutra: how far down the page is when it leaves the screen, so a tab whose page was closed to
// save memory opens at the same place.
(() => {
  if (window.top !== window) return;
  document.addEventListener("visibilitychange", () => {
    if (document.hidden && window.ipc) window.ipc.postMessage("scroll:" + Math.round(scrollY));
  });
})();
