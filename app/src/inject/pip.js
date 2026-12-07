// AxNox Browser picture-in-picture: the page's video fills the window it was moved into.
// Put in the page only when PIP starts (not on every page). `on()` tells the app whether a
// video was found ("pip:found" / "pip:none"); the hover bar sends "pip:back", "pip:close",
// "pip:drag".
(() => {
  if (window.__axnoxPip) return;
  const send = (m) => window.ipc && window.ipc.postMessage(m);
  let video = null;
  let saved = []; // [element, style attribute or null]
  let host = null;
  let sheet = null;
  let hideTimer = 0;

  const size = (v) => {
    const r = v.getBoundingClientRect();
    return r.width * r.height;
  };
  const pick = () => {
    const all = [...document.querySelectorAll("video")].filter((v) => v.readyState > 0 || v.currentSrc);
    const playing = all.filter((v) => !v.paused && !v.ended);
    const list = playing.length ? playing : all;
    return list.sort((a, b) => size(b) - size(a))[0] || null;
  };
  const keep = (el) => saved.push([el, el.getAttribute("style")]);

  const ICON = {
    play: "M8 5v14l11-7z",
    pause: "M7 5h4v14H7zM13 5h4v14h-4z",
    back: "M4 5h16v14H4zM9 9l-3 3 3 3M6 12h8",
    close: "M6 6l12 12M18 6L6 18",
  };
  const button = (name, label, act) => {
    const b = document.createElement("button");
    b.title = label;
    b.innerHTML = `<svg viewBox="0 0 24 24"><path d="${ICON[name]}"/></svg>`;
    b.addEventListener("mousedown", (e) => e.stopPropagation());
    b.addEventListener("click", (e) => {
      e.stopPropagation();
      act(b);
    });
    return b;
  };

  const bar = () => {
    host = document.createElement("div");
    host.style.cssText = "position:fixed;inset:0;z-index:2147483647;pointer-events:none";
    const root = host.attachShadow({ mode: "closed" });
    root.innerHTML = `<style>
      .bar{position:absolute;left:0;right:0;top:0;height:44px;display:flex;align-items:center;gap:4px;
        padding:0 8px;background:linear-gradient(#000a,#0000);opacity:0;transition:opacity .15s;
        pointer-events:auto;cursor:move}
      .bar.on{opacity:1}
      .sp{flex:1}
      button{all:unset;width:30px;height:30px;border-radius:6px;display:grid;place-items:center;cursor:pointer}
      button:hover{background:#fff3}
      svg{width:18px;height:18px;fill:none;stroke:#fff;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}
      .play svg{fill:#fff;stroke:none}
    </style><div class="bar"></div>`;
    const el = root.querySelector(".bar");
    const play = button(video.paused ? "play" : "pause", "재생/일시정지", () => {
      if (video.paused) video.play();
      else video.pause();
    });
    play.className = "play";
    const sync = () => (play.querySelector("path").setAttribute("d", ICON[video.paused ? "play" : "pause"]));
    video.addEventListener("play", sync);
    video.addEventListener("pause", sync);
    const sp = document.createElement("div");
    sp.className = "sp";
    el.append(play, sp, button("back", "탭으로 돌아가기", () => send("pip:back")), button("close", "닫기", () => send("pip:close")));
    el.addEventListener("mousedown", (e) => {
      if (e.button === 0) send("pip:drag");
    });
    const show = () => {
      el.classList.add("on");
      clearTimeout(hideTimer);
      hideTimer = setTimeout(() => el.classList.remove("on"), 2000);
    };
    addEventListener("mousemove", show, true);
    host._show = show;
    host._off = () => removeEventListener("mousemove", show, true);
    document.documentElement.append(host);
  };

  window.__axnoxPip = {
    on() {
      if (host) return true; // already on (asked twice)
      video = pick();
      if (!video) {
        send("pip:none");
        return false;
      }
      // fixed positioning breaks inside a transformed or contained ancestor: undo those
      for (let el = video.parentElement; el && el !== document.documentElement; el = el.parentElement) {
        keep(el);
        el.style.setProperty("transform", "none", "important");
        el.style.setProperty("contain", "none", "important");
        el.style.setProperty("filter", "none", "important");
        el.style.setProperty("will-change", "auto", "important");
      }
      keep(video);
      video.style.cssText +=
        ";position:fixed!important;inset:0!important;width:100vw!important;height:100vh!important;" +
        "max-width:none!important;max-height:none!important;object-fit:contain!important;" +
        "background:#000!important;z-index:2147483646!important;margin:0!important;transform:none!important";
      sheet = document.createElement("style");
      sheet.textContent = "html,body{overflow:hidden!important}";
      document.documentElement.append(sheet);
      bar();
      send("pip:found");
      return true;
    },
    off(pause) {
      if (pause && video) video.pause();
      for (const [el, s] of saved.reverse()) {
        if (s === null) el.removeAttribute("style");
        else el.setAttribute("style", s);
      }
      saved = [];
      if (sheet) sheet.remove();
      if (host) {
        host._off();
        host.remove();
      }
      sheet = host = video = null;
      delete window.__axnoxPip;
    },
  };
})();
