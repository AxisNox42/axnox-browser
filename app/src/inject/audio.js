// Lepton (CEF): tell the app whether this frame plays sound, so a tab with music is never frozen
// and keeps full speed. Counts <audio>/<video> elements that play, are not muted and have volume.
(() => {
  if (!window.ipc) return;
  let last = false;
  const check = () => {
    let on = false;
    for (const m of document.querySelectorAll("audio, video")) {
      if (!m.paused && !m.ended && !m.muted && m.volume > 0 && m.readyState > 2) { on = true; break; }
    }
    if (on !== last) window.ipc.postMessage((last = on) ? "audible:1" : "audible:0");
  };
  for (const t of ["playing", "pause", "ended", "emptied", "volumechange"]) addEventListener(t, () => setTimeout(check, 0), true);
  addEventListener("pagehide", () => { if (last) window.ipc.postMessage((last = false, "audible:0")); });
})();
