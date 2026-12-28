(to) => {
  const can = (e) => e.scrollHeight > e.clientHeight + 1;
  const root = document.scrollingElement || document.documentElement;
  let box = root;
  // apps often keep the page still and scroll a box inside it
  if (!can(root)) {
    for (let e = document.elementFromPoint(innerWidth / 2, innerHeight / 2); e; e = e.parentElement) {
      if (can(e) && /auto|scroll|overlay/.test(getComputedStyle(e).overflowY)) { box = e; break; }
    }
  }
  const page = box.clientHeight * 0.9;
  const top = { top: 0, bottom: box.scrollHeight, up: box.scrollTop - page, down: box.scrollTop + page }[to];
  box.scrollTo({ top, behavior: "smooth" });
}
