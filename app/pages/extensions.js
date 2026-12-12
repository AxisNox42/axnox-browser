// Extensions page: shows what the app says (window.axnoxExt) and sends what is clicked.
const $ = (id) => document.getElementById(id);
const send = (cmd, more) => window.ipc?.postMessage(JSON.stringify({ cmd, ...more }));

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function button(text, onclick, cls = "btn sm") {
  const b = el("button", cls, text);
  b.onclick = onclick;
  return b;
}

function row(icon, name, small) {
  const r = el("div", "row");
  const i = el("span", icon ? "ico img" : "ico", icon ? undefined : name[0]);
  if (icon) i.append(Object.assign(el("img"), { src: icon, alt: "" }));
  const t = el("div", "t");
  t.append(el("b", "", name), el("small", "", small));
  r.append(i, t);
  return r;
}

const ask = $("ask");
ask.oncancel = () => send("ext_decline");
$("no").onclick = () => { ask.close(); send("ext_decline"); };
$("yes").onclick = () => { ask.close(); send("ext_agree"); };
$("store").onclick = () => send("ext_store");
$("file").onclick = () => send("ext_file");

// clicking "삭제" once asks, a second time removes
let removing = null;
let last = null;

window.axnoxExt = (d) => {
  last = d;
  const locked = !!d.busy || !!d.ask || !d.supported;
  $("file").disabled = locked;
  $("file").textContent = d.busy === "file" ? "여는 중…" : "내 파일로 추가";
  $("message").textContent = d.supported ? d.message : "Mac 버전에서는 아직 확장 프로그램을 쓸 수 없습니다";
  $("message").hidden = !$("message").textContent;
  $("message").className = d.failed ? "err" : "";

  $("have").replaceChildren(...d.installed.map((x) => {
    const r = row(x.icon, x.name, `버전 ${x.version}${x.newer ? " · 새 버전 있음" : ""}`);
    r.classList.toggle("off", !x.on);
    if (x.newer) {
      const b = button(d.busy === x.id ? "받는 중…" : "업데이트", () => send("ext_install", { id: x.id }));
      b.disabled = locked;
      r.append(b);
    }
    if (x.options && x.on) r.append(button("옵션", () => send("ext_options", { id: x.id })));
    const sure = removing === x.id;
    r.append(button(sure ? "정말 삭제" : "삭제", () => {
      removing = sure ? null : x.id;
      if (sure) send("ext_remove", { id: x.id });
      else window.axnoxExt(last);
    }, "btn sm danger"));
    const t = button("", () => send("ext_on", { id: x.id, on: !x.on }), x.on ? "toggle on" : "toggle");
    t.setAttribute("role", "switch");
    t.setAttribute("aria-checked", x.on);
    t.setAttribute("aria-label", `${x.name} 켜기`);
    r.append(t);
    return r;
  }));
  if (!d.installed.length) $("have").replaceChildren(el("p", "empty", "아직 없습니다. 아래 추천에서 골라 추가해 보세요."));

  $("offers").replaceChildren(...d.offers.map((x) => {
    const r = row(null, x.name, x.about);
    const from = button("웹 스토어에서 보기", () => send("ext_home", { id: x.id }), "link");
    r.querySelector(".t").append(from);
    const b = button(d.busy === x.id ? "받는 중…" : "추가", () => send("ext_install", { id: x.id }));
    b.disabled = locked;
    r.append(b);
    return r;
  }));
  $("offerBox").hidden = !d.offers.length;

  if (d.ask && !ask.open) {
    $("askName").textContent = `${d.ask.name} ${d.ask.version}`;
    $("askFrom").textContent = d.ask.store
      ? "Chrome 웹 스토어에서 받았습니다. 추가하면 이런 일을 할 수 있습니다"
      : "내 파일입니다. 믿을 수 있는 곳에서 받은 파일만 추가하세요. 추가하면 이런 일을 할 수 있습니다";
    $("askCan").replaceChildren(...(d.ask.can.length ? d.ask.can : ["특별한 권한을 요구하지 않습니다"]).map((c) => el("li", "", c)));
    ask.showModal();
  } else if (!d.ask && ask.open) {
    ask.close();
  }
};

send("ext_get");
