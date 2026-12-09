// AxNox Browser (macOS): find in page. WKWebView has no find bar of its own; this one lives in
// a closed shadow root so the page's styles don't reach it. Cmd+F / menu open it, Enter and
// Cmd+G go to the next match, Shift for the previous one, Esc closes.
(() => {
  if (window.top !== window || window.__axnoxFind) return;
  window.__axnoxFind = true;
  let host = null, input = null, last = '';
  const go = (back) => {
    const q = input && input.value;
    if (!q) return;
    if (q !== last) { last = q; try { getSelection().removeAllRanges(); } catch (_) {} }
    const hit = window.find(q, false, back, true, false, false, false);
    input.dataset.miss = hit ? '' : '1';
    input.focus();
  };
  const close = () => { if (host) { host.remove(); host = null; input = null; } };
  const open = () => {
    if (host) { input.focus(); input.select(); return; }
    host = document.createElement('axnox-find');
    host.style.cssText = 'all:initial;position:fixed;top:10px;right:14px;z-index:2147483647';
    const root = host.attachShadow({ mode: 'closed' });
    root.innerHTML = `<style>
      .bar{display:flex;gap:4px;align-items:center;padding:6px;border-radius:8px;background:#1c1d22;
        border:1px solid #3a3c45;box-shadow:0 6px 20px rgba(0,0,0,.35);font:13px -apple-system,sans-serif;color:#e8e9ee}
      input{width:200px;padding:5px 8px;border-radius:5px;border:1px solid #3a3c45;background:#121317;color:inherit;font:inherit;outline:none}
      input:focus{border-color:#6c7bff} input[data-miss="1"]{border-color:#e5484d}
      button{width:26px;height:26px;border:0;border-radius:5px;background:transparent;color:inherit;font:inherit;cursor:pointer}
      button:hover{background:#2a2c33}</style>
      <div class="bar"><input placeholder="페이지에서 찾기"><button data-k="up" title="이전 (Shift+Enter)">↑</button>
      <button data-k="down" title="다음 (Enter)">↓</button><button data-k="x" title="닫기 (Esc)">✕</button></div>`;
    input = root.querySelector('input');
    input.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Enter') { e.preventDefault(); go(e.shiftKey); }
      else if (e.key === 'Escape') { e.preventDefault(); close(); }
    });
    root.querySelectorAll('button').forEach((b) => b.addEventListener('click', () => {
      const k = b.dataset.k; if (k === 'x') close(); else go(k === 'up');
    }));
    (document.body || document.documentElement).appendChild(host);
    const sel = String(getSelection() || '').trim();
    if (sel && sel.length < 100) input.value = sel;
    input.focus(); input.select();
  };
  document.addEventListener('axnox-find', open);
  window.addEventListener('keydown', (e) => {
    if (!e.metaKey || e.ctrlKey || e.altKey) return;
    const k = e.key.toLowerCase();
    if (k === 'f' && !e.shiftKey) { e.preventDefault(); open(); }
    else if (k === 'g' && host) { e.preventDefault(); go(e.shiftKey); }
  }, true);
})();
