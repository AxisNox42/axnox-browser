// Page background: the web view's own background is dark (no white flash between pages),
// so a page that paints no background of its own would show its default black text on it.
// Other browsers show such pages on white. Here the page gets the standard canvas color
// (`Canvas`: white, or dark when the page itself asks for a dark color scheme) — only when
// neither <html> nor <body> paints anything, and only in the top frame (frames stay see-through).
(() => {
  if (window.top !== window) return;
  const ID = "axnox-canvas";
  const clear = (s) => {
    const c = s.backgroundColor;
    return (c === "transparent" || /^rgba\(.*,\s*0\)$/.test(c)) && s.backgroundImage === "none";
  };
  const check = () => {
    const de = document.documentElement;
    if (!de || !(document instanceof HTMLDocument)) return;
    const own = document.getElementById(ID);
    if (own) own.disabled = true; // measure the page without our rule
    const bare = clear(getComputedStyle(de)) && (!document.body || clear(getComputedStyle(document.body)));
    if (bare && !own) {
      const st = document.createElement("style");
      st.id = ID;
      // zero specificity: any rule of the page wins
      st.textContent = ":where(html){background-color:Canvas}";
      (document.head || de).append(st);
    } else if (own) {
      own.disabled = !bare;
    }
  };
  document.addEventListener("DOMContentLoaded", check);
  window.addEventListener("load", () => {
    check();
    setTimeout(check, 1500); // pages that set their colors from script after loading
  });
})();
