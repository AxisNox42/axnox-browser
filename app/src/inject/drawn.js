// Lutra (CEF): what this frame has the GPU process draw, asked before that process is restarted.
// A video counts once it has a picture (also paused: the picture must stay, and
// loading alone already takes the memory); a canvas unless
// it is tiny.
(() => {
  if (!window.ipc) return;
  let found = "nothing";
  const look = (root) => {
    for (const e of root.querySelectorAll("*")) {
      if (e.localName === "video") {
        if (!e.paused || e.currentTime > 0 || e.readyState > 1) return (found = "video");
      } else if (e.localName === "canvas") {
        if (e.width >= 64 && e.height >= 64) found = "canvas";
      }
      if (e.shadowRoot && look(e.shadowRoot)) return found;
    }
  };
  look(document);
  window.ipc.postMessage("drawn:" + found);
})();
