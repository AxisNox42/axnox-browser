// AxNox Browser (macOS): page events WebKit does not report to the app, and the browser's
// own shortcuts (WebKit hands every key to the page first). Messages carry a token so a
// site cannot fake them; `post` is taken before any page script runs.
(() => {
  const T = "__TOKEN__";
  if (!window.ipc) return;
  const post = window.ipc.postMessage.bind(window.ipc);
  const send = (m) => post(T + m);
  const top = window.top === window;

  // shortcuts: Cmd plays Ctrl's part; Ctrl+Tab stays Ctrl+Tab
  const isShortcut = (e) => {
    const k = e.keyCode, m = e.metaKey, c = e.ctrlKey, s = e.shiftKey, a = e.altKey;
    if (k === 9 && c && !m && !a) return true; // Ctrl+(Shift+)Tab
    if (k === 112 || k === 117 || k === 122) return !m && !c && !a && !s; // F1, F6, F11
    if (!m || c) return false;
    if (!a && !s) return [84, 87, 76, 74, 188].includes(k) || (k >= 49 && k <= 57); // T W L J , 1-9
    if (!a && s) return k === 84; // Shift+T
    if (a && !s) return [67, 85, 80, 220, 189].includes(k); // C U P \ -
    return false;
  };
  addEventListener("keydown", (e) => {
    if (!isShortcut(e)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    send("key:" + [e.keyCode, +e.metaKey, +e.ctrlKey, +e.shiftKey, +e.altKey].join(","));
  }, true);

  if (!top) return;
  addEventListener("focus", () => send("focus"));

  // address changes without a page load (pushState, back/forward inside a page)
  let last = location.href;
  const nav = () => {
    if (location.href !== last) {
      last = location.href;
      send("nav:" + last);
    }
  };
  for (const f of ["pushState", "replaceState"]) {
    const o = history[f];
    history[f] = function () {
      const r = o.apply(this, arguments);
      nav();
      return r;
    };
  }
  addEventListener("popstate", nav);
  addEventListener("hashchange", nav);

  // sound playing
  let audible = false;
  const audio = () => {
    const on = [...document.querySelectorAll("video,audio")].some((m) => !m.paused && !m.muted && m.volume > 0);
    if (on !== audible) {
      audible = on;
      send("audio:" + (on ? 1 : 0));
    }
  };
  for (const ev of ["play", "playing", "pause", "ended", "volumechange", "emptied"]) addEventListener(ev, audio, true);

  // full screen video
  const fs = () => send("fs:" + (document.fullscreenElement || document.webkitFullscreenElement ? 1 : 0));
  document.addEventListener("fullscreenchange", fs);
  document.addEventListener("webkitfullscreenchange", fs);

  // site icon as PNG (same-origin icons; others taint the canvas and are skipped)
  const icon = () => {
    const l = document.querySelector("link[rel~='icon'],link[rel='apple-touch-icon']");
    const img = new Image();
    img.onload = () => {
      try {
        const c = document.createElement("canvas");
        c.width = c.height = 32;
        c.getContext("2d").drawImage(img, 0, 0, 32, 32);
        send("fav:" + c.toDataURL("image/png").split(",")[1]);
      } catch (_) {}
    };
    img.src = l ? l.href : location.origin + "/favicon.ico";
  };
  if (document.readyState === "complete") icon();
  else addEventListener("load", icon);
})();
