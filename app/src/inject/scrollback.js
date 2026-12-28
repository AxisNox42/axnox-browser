// Lutra: puts a page that was closed to save memory back where it was, as soon as it is long
// enough. Gives up when the user moves the page or after a while.
((y) => {
  const end = Date.now() + 10000;
  let stop = false;
  for (const t of ["wheel", "keydown", "mousedown", "touchstart"]) addEventListener(t, () => (stop = true), { capture: true, once: true, passive: true });
  const step = () => {
    if (stop || Date.now() > end || location.hash) return;
    const el = document.scrollingElement;
    if (el && el.scrollHeight - innerHeight >= y) return scrollTo({ top: y, behavior: "instant" });
    setTimeout(step, 100);
  };
  step();
})
