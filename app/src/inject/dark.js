// Lutra (CEF), only while "밝은 사이트도 어둡게" is on: the engine recolors light pages itself; this keeps it
// off documents that are dark already, or whose site the user turned it off on. `only light` is the
// engine's own opt-out and leaves the page as it was written. Run again with another MODE to change it:
// "auto", "off" (this site: never), "none" (the setting was turned off: leave no trace).
(() => {
  const MODE = "__MODE__";
  const KEY = Symbol.for("lutra.dark");
  if (window[KEY]) return window[KEY](MODE);
  if (MODE === "none" || !(document instanceof HTMLDocument)) return;
  let mode = MODE;
  const de = () => document.documentElement;
  const sheet = (css) => { const x = new CSSStyleSheet(); x.replaceSync(css); return x; };
  const ALL = sheet(":root{color-scheme:only light !important}");
  // a dark page keeps <html> out: its scroll bar stays dark
  const INSIDE = sheet(":root>*{color-scheme:only light !important}");
  // on recolored pages: small pictures the engine leaves dark, or makes dark (see `lift` below)
  const TAG = "data-lutra-dark";
  const LIFT = sheet(`[${TAG}]{color-scheme:only light !important}[${TAG}=flip]{filter:invert(1) hue-rotate(180deg) !important}`);
  const mark = (want) => {
    const now = document.adoptedStyleSheets;
    const others = now.filter((s) => s !== ALL && s !== INSIDE && s !== LIFT);
    if (now.length - others.length === (want ? 1 : 0) && (!want || now.includes(want))) return;
    document.adoptedStyleSheets = want ? [...others, want] : others;
  };

  // [lightness 0..1, alpha] of any CSS color
  let ctx;
  const read = (c) => {
    let m = /^rgba?\((\d+), (\d+), (\d+)(?:, ([\d.]+))?\)$/.exec(c);
    if (!m) {
      ctx ??= Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", { willReadFrequently: true });
      if (!ctx) return [1, 0];
      ctx.clearRect(0, 0, 1, 1);
      ctx.fillStyle = "#0000";
      ctx.fillStyle = c;
      ctx.fillRect(0, 0, 1, 1);
      const d = ctx.getImageData(0, 0, 1, 1).data;
      m = [0, d[0], d[1], d[2], d[3] / 255];
    }
    return [(0.2126 * m[1] + 0.7152 * m[2] + 0.0722 * m[3]) / 255, m[4] === undefined ? 1 : +m[4]];
  };

  const declaresDark = () =>
    getComputedStyle(de()).colorScheme.includes("dark") ||
    [...document.querySelectorAll('meta[name="color-scheme" i]')].some((m) => /dark/i.test(m.content));

  // The background most of the page lies on: its lightness, or null (a picture, or nothing painted).
  const surface = () => {
    const w = innerWidth, h = innerHeight;
    const area = de().clientWidth * Math.max(de().scrollHeight, h);
    const seen = new Set();
    for (const fy of [0.5, 0.15, 0.85]) for (const fx of [0.5, 0.1, 0.9]) {
      for (const e of document.elementsFromPoint(w * fx, h * fy)) {
        if (seen.has(e) || e === document.body || e === de()) continue;
        seen.add(e);
        if (/^(img|video|canvas|iframe|svg|picture)$/.test(e.localName)) continue;
        const r = e.getBoundingClientRect();
        if (r.width < w * 0.7 || r.height < h * 0.7) continue;
        const s = getComputedStyle(e);
        if (!(s.position === "fixed" || r.width * r.height >= area * 0.7)) continue;
        const [l, a] = read(s.backgroundColor);
        if (a >= 0.9) return l;
        if (s.backgroundImage !== "none") return null;
      }
    }
    for (const e of [document.body, de()]) {
      if (!e) continue;
      const s = getComputedStyle(e);
      const [l, a] = read(s.backgroundColor);
      if (a >= 0.9) return l;
      if (s.backgroundImage !== "none") return null;
    }
    return null;
  };

  const isDark = () => {
    const l = surface();
    if (l !== null) return l < 0.4;
    // no plain background: light text means it was made for a dark one
    return !!document.body && read(getComputedStyle(document.body).color)[0] > 0.6;
  };

  // Nothing is painted in between: measured first without our rule, then as the page was written
  // (while the engine recolors, system colors read as dark ones).
  const check = () => {
    if (mode === "none" || !de()) return;
    let want = null;
    try {
      mark(null);
      if (!declaresDark()) {
        mark(ALL);
        want = mode === "off" ? ALL : isDark() ? INSIDE : LIFT;
      }
    } catch { /* recolored like any page */ }
    mark(want);
    watch();
    lift(want === LIFT);
  };

  // ---- logos and icons that would sink into the dark page ----
  // Three kinds, all small: a dark picture on a transparent ground (flipped to light), an icon cut out of
  // a background color with a mask (the engine takes it for a background), and a colorful inline svg
  // (the engine darkens it: kept as it is).
  const SMALL = 120, WIDE = 480;
  const lum = (r, g, b) => {
    const f = (v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
  };
  const SINKS = 0.12; // less than 3:1 against the dark page
  // [luminance, vivid] of a CSS color, null when it paints nothing
  const paint = (c) => {
    const m = /^rgba?\((\d+), (\d+), (\d+)(?:, ([\d.]+))?\)$/.exec(c);
    if (!m || (m[4] !== undefined && +m[4] < 0.1)) return null;
    const [r, g, b] = [+m[1], +m[2], +m[3]];
    return [lum(r, g, b), Math.max(r, g, b) - Math.min(r, g, b) > 60];
  };
  // a site that flips it itself, or lays it on a picture, knows better
  const leaveAlone = (e) => {
    for (let a = e; a && a !== de(); a = a.parentElement) {
      const s = getComputedStyle(a);
      if (s.filter !== "none" || (a !== e && s.backgroundImage.includes("url("))) return true;
    }
    return false;
  };

  const verdicts = new Map(); // picture address -> does it sink
  const closed = new Set(); // hosts whose pictures can't be read
  const sinks = async (src) => {
    const host = new URL(src, location.href).host;
    if (closed.has(host)) return false;
    const i = new Image();
    i.crossOrigin = "anonymous";
    i.src = src;
    try { await i.decode(); } catch { closed.add(host); return false; }
    const k = Math.min(1, 96 / Math.max(i.naturalWidth, i.naturalHeight, 1));
    const w = Math.max(1, Math.round(i.naturalWidth * k)), h = Math.max(1, Math.round(i.naturalHeight * k));
    const c = new OffscreenCanvas(w, h).getContext("2d", { willReadFrequently: true });
    c.drawImage(i, 0, 0, w, h);
    const d = c.getImageData(0, 0, w, h).data;
    let clear = 0, solid = 0, dark = 0, light = 0;
    const colors = new Map();
    for (let p = 0; p < d.length; p += 4) {
      if (d[p + 3] < 26) { clear++; continue; }
      if (d[p + 3] < 128) continue;
      solid++;
      const l = lum(d[p], d[p + 1], d[p + 2]);
      if (l < SINKS) dark++; else if (l > 0.5) light++;
      const q = (d[p] >> 5 << 6) | (d[p + 1] >> 5 << 3) | (d[p + 2] >> 5);
      colors.set(q, (colors.get(q) || 0) + 1);
    }
    // a few flat colors: a logo, not a cut-out photo
    const flat = [...colors.values()].sort((a, b) => b - a).slice(0, 4).reduce((a, b) => a + b, 0);
    return solid > 0 && clear > (w * h) * 0.1 && dark > solid * 0.3 && dark > light * 2 && flat > solid * 0.6;
  };

  const liftImage = async (i) => {
    const src = i.currentSrc;
    if (!src || !i.complete || /\.jpe?g($|\?)/i.test(src)) return;
    const r = i.getBoundingClientRect();
    if (r.height > SMALL || r.width > WIDE || (!r.height && (i.naturalHeight > SMALL * 2 || i.naturalWidth > WIDE * 2))) return;
    if (!verdicts.has(src)) {
      if (verdicts.size >= 300) return;
      verdicts.set(src, sinks(src).catch(() => false));
    }
    const yes = (await verdicts.get(src)) && i.currentSrc === src && !(i.getAttribute(TAG) === null && leaveAlone(i));
    if (yes) i.setAttribute(TAG, "flip"); else i.removeAttribute(TAG);
  };

  const liftIcon = (e) => {
    const s = getComputedStyle(e);
    if (s.maskImage === "none") return;
    const c = paint(s.backgroundColor);
    if (!c || e.offsetHeight > SMALL || e.offsetWidth > SMALL) return;
    e.setAttribute(TAG, c[0] < SINKS ? "flip" : "keep");
  };

  const liftSvg = (e) => {
    const r = e.getBoundingClientRect();
    if (!r.height || r.height > SMALL || r.width > WIDE) return;
    let vivid = false;
    for (const p of e.querySelectorAll("path,rect,circle,ellipse,polygon,polyline,line,text,use")) {
      if (p.localName === "use") return;
      const s = getComputedStyle(p);
      for (const c of [paint(s.fill), paint(s.stroke)]) {
        if (!c) continue;
        if (c[0] < SINKS) return;
        vivid ||= c[1];
      }
    }
    if (vivid) e.setAttribute(TAG, "keep");
  };

  let lifting = false, scanning = false, again = false;
  const scan = () => {
    if (scanning) { again = true; return; }
    scanning = true;
    const list = document.querySelectorAll(`img,svg:not([${TAG}]),:is(span,i,a,button,div,em,b):empty:not([${TAG}])`);
    let n = 0;
    const step = (idle) => {
      for (let k = 0; lifting && n < list.length && (k < 20 || idle.timeRemaining() > 2); k++) {
        const e = list[n++];
        try {
          if (e.localName === "img") liftImage(e);
          else if (e.localName === "svg") { if (!e.parentElement?.closest("svg")) liftSvg(e); }
          else liftIcon(e);
        } catch { /* gone */ }
      }
      if (lifting && n < list.length) return void requestIdleCallback(step, { timeout: 500 });
      scanning = false;
      if (again) { again = false; setTimeout(scan, 1000); }
    };
    requestIdleCallback(step, { timeout: 500 });
  };
  const loaded = (ev) => { if (lifting && ev.target?.localName === "img") liftImage(ev.target); };
  const added = new MutationObserver((l) => { if (l.some((m) => m.addedNodes.length)) scan(); });
  const lift = (on) => {
    if (on === lifting) return on && scan();
    lifting = on;
    if (on) {
      addEventListener("load", loaded, true);
      added.observe(de(), { childList: true, subtree: true });
      scan();
    } else {
      removeEventListener("load", loaded, true);
      added.disconnect();
    }
  };

  // sites that switch their own theme do it with an attribute of <html> or <body>
  let timer = 0, last = 0;
  const soon = () => {
    if (timer) return;
    timer = setTimeout(() => { timer = 0; last = performance.now(); check(); }, performance.now() - last > 1000 ? 30 : 1000);
  };
  const attrs = new MutationObserver(soon);
  let watched = null;
  const watch = () => {
    if (watched === document.body) return;
    watched = document.body;
    attrs.disconnect();
    attrs.observe(de(), { attributes: true });
    if (watched) attrs.observe(watched, { attributes: true });
  };

  Object.defineProperty(window, KEY, { value: (m) => {
    mode = m;
    if (m === "none") {
      attrs.disconnect();
      watched = null;
      mark(null);
      lift(false);
      for (const e of document.querySelectorAll(`[${TAG}]`)) e.removeAttribute(TAG);
    } else check();
  } });

  if (mode === "off") mark(ALL);
  if (document.readyState === "loading") {
    // right before the first paint: styles are there by then
    const body = new MutationObserver(() => {
      if (!document.body) return;
      body.disconnect();
      requestAnimationFrame(check);
    });
    body.observe(document, { childList: true, subtree: true });
    document.addEventListener("DOMContentLoaded", check);
  } else check();
  addEventListener("load", () => { check(); setTimeout(check, 1500); setTimeout(check, 4000); });
})();
