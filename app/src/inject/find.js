// Lepton (CEF): a click in the page wipes the find highlights. While the find bar is open (the
// app sets window.__leptonFind), tell the app after each click so it marks them again.
(() => {
  if (!window.ipc) return;
  const press = () => { if (window.__leptonFind) setTimeout(() => window.ipc.postMessage("find:press"), 150); };
  addEventListener("mouseup", press, true);
  addEventListener("contextmenu", press, true);
})();
