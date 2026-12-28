// Lutra dual tab: a plain click on a link in the first pane opens it in the second one. Run by the
// app in that pane's page, and again to turn it off. Caught before the page's own scripts, so it
// also works where they would only change the page's insides (YouTube).
(on) => {
  const key = "__lutraDual";
  if (window[key]) { window[key].on = on; return; }
  if (!on) return;
  const state = { on: true };
  Object.defineProperty(window, key, { value: state });

  const linkOf = (e) => {
    for (const n of e.composedPath()) {
      if (n instanceof Element && (n.localName === "a" || n.localName === "area") && typeof n.href === "string" && n.hasAttribute("href")) return n;
    }
    return null;
  };
  // links that are really buttons, menus or downloads
  const isButton = (a) => a.hasAttribute("download") || a.getAttribute("role") === "button" || a.hasAttribute("aria-haspopup") || a.hasAttribute("aria-expanded");

  window.addEventListener("click", (e) => {
    if (!state.on || !e.isTrusted || e.defaultPrevented || e.button !== 0 || e.ctrlKey || e.shiftKey || e.altKey || e.metaKey) return;
    const a = linkOf(e);
    if (!a || isButton(a) || !/^https?:/.test(a.href) || !window.ipc) return;
    // a named frame of this page stays its own business
    if (a.target && !/^_(self|blank|top|parent)$/i.test(a.target)) return;
    // to a place on this very page
    if (a.hash !== "" || a.getAttribute("href").trim().endsWith("#")) {
      if (a.href.split("#")[0] === location.href.split("#")[0]) return;
    }
    e.preventDefault();
    e.stopImmediatePropagation();
    window.ipc.postMessage("dual:" + a.href);
  }, true);
}
