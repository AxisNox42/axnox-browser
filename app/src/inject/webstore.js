// Chrome Web Store: a button of our own, since the store's works only in Chrome and Edge.
// It only says "add"; the app goes by the address of this page and asks the user first.
(() => {
  if (location.host !== "chromewebstore.google.com" || window.top !== window) return;
  // The store's own button (CEF only): Chromium would install by itself, its download showing up
  // as an ordinary one, and then crash looking for a tab of a Chrome window to say it is done.
  // So that button says "add" to the app too.
  const take = () => {
    const api = window.chrome?.webstorePrivate;
    if (!api?.beginInstallWithManifest3 || api.beginInstallWithManifest3.lepton) return;
    const add = (_details, done) => {
      window.ipc?.postMessage("store:add");
      if (typeof done !== "function") return Promise.resolve("user_cancelled");
      setTimeout(() => done("user_cancelled"));
    };
    add.lepton = true;
    Object.defineProperty(api, "beginInstallWithManifest3", { value: add, configurable: true, writable: true });
  };
  let bar = null;
  const make = () => {
    const host = document.createElement("div");
    const set = (e, css) => Object.assign(e.style, css);
    set(host, { position: "fixed", left: "0", right: "0", bottom: "24px", zIndex: "2147483647", display: "flex", justifyContent: "center", pointerEvents: "none" });
    const root = host.attachShadow({ mode: "closed" });
    const b = document.createElement("button");
    b.textContent = "Lutra에 추가";
    set(b, {
      pointerEvents: "auto", cursor: "pointer", font: "600 15px 'Segoe UI', 'Malgun Gothic', sans-serif", padding: "14px 26px",
      color: "#121315", background: "#ffffff", border: "1px solid rgba(0,0,0,.2)", borderRadius: "14px", boxShadow: "0 8px 28px rgba(0,0,0,.35)",
    });
    b.addEventListener("click", (e) => {
      if (e.isTrusted) window.ipc?.postMessage("store:add");
    });
    root.append(b);
    return host;
  };
  // the store moves between pages without loading them anew
  const look = () => {
    take();
    const on = /^\/detail\/(.*\/)?[a-p]{32}(\/|$)/.test(location.pathname);
    if (on && document.body && !bar?.isConnected) document.body.append((bar ??= make()));
    if (!on) bar?.remove();
  };
  take();
  setInterval(look, 500);
  document.addEventListener("DOMContentLoaded", look);
})();
