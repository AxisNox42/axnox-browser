// Made by the app (app/src/pages.rs): search engines, shortcuts and limits the pages share.
const AXNOX = {
  "engines": [
    {
      "host": "google.com",
      "name": "Google",
      "template": "https://www.google.com/search?q={q}"
    },
    {
      "host": "search.naver.com",
      "name": "Naver",
      "template": "https://search.naver.com/search.naver?query={q}"
    },
    {
      "host": "duckduckgo.com",
      "name": "DuckDuckGo",
      "template": "https://duckduckgo.com/?q={q}"
    },
    {
      "host": "bing.com",
      "name": "Bing",
      "template": "https://www.bing.com/search?q={q}"
    }
  ],
  "keys": {
    "address": "Ctrl+L",
    "address-2": "F6",
    "address-3": "Alt+D",
    "bookmark": "Ctrl+D",
    "close-tab": "Ctrl+W",
    "compact": "Ctrl+Alt+C",
    "downloads": "Ctrl+J",
    "fullscreen": "F11",
    "help": "F1",
    "history": "Ctrl+H",
    "last-tab": "Ctrl+9",
    "mute-tab": "Ctrl+M",
    "new-private-window": "Ctrl+Shift+N",
    "new-tab": "Ctrl+T",
    "new-window": "Ctrl+N",
    "next-tab": "Ctrl+Tab",
    "palette": "Ctrl+K",
    "pip": "Ctrl+Alt+P",
    "prev-tab": "Ctrl+Shift+Tab",
    "reopen": "Ctrl+Shift+T",
    "search-tabs": "Ctrl+Shift+A",
    "settings": "Ctrl+,",
    "split-down": "Ctrl+Alt+-",
    "split-right": "Ctrl+Alt+\\",
    "tab-1": "Ctrl+1",
    "tab-2": "Ctrl+2",
    "tab-3": "Ctrl+3",
    "tab-4": "Ctrl+4",
    "tab-5": "Ctrl+5",
    "tab-6": "Ctrl+6",
    "tab-7": "Ctrl+7",
    "tab-8": "Ctrl+8",
    "ungroup": "Ctrl+Alt+U"
  },
  "keysMac": {
    "address": "⌘L",
    "address-2": "F6",
    "address-3": "⌥D",
    "bookmark": "⌘D",
    "close-tab": "⌘W",
    "compact": "⌥⌘C",
    "downloads": "⌘J",
    "fullscreen": "F11",
    "help": "F1",
    "history": "⌘H",
    "last-tab": "⌘9",
    "mute-tab": "⌘M",
    "new-private-window": "⇧⌘N",
    "new-tab": "⌘T",
    "new-window": "⌘N",
    "next-tab": "Ctrl+Tab",
    "palette": "⌘K",
    "pip": "⌥⌘P",
    "prev-tab": "Ctrl+Shift+Tab",
    "reopen": "⇧⌘T",
    "search-tabs": "⇧⌘A",
    "settings": "⌘,",
    "split-down": "⌥⌘-",
    "split-right": "⌥⌘\\",
    "tab-1": "⌘1",
    "tab-2": "⌘2",
    "tab-3": "⌘3",
    "tab-4": "⌘4",
    "tab-5": "⌘5",
    "tab-6": "⌘6",
    "tab-7": "⌘7",
    "tab-8": "⌘8",
    "ungroup": "⌥⌘U"
  },
  "side": {
    "max": 480,
    "min": 180,
    "size": 260
  }
};
AXNOX.key = (id) => (/Mac/.test(navigator.platform) ? AXNOX.keysMac : AXNOX.keys)[id] ?? id;
// <kbd data-key="new-tab"></kbd> shows that shortcut
document.addEventListener("DOMContentLoaded", () => {
  for (const el of document.querySelectorAll("[data-key]")) el.textContent = AXNOX.key(el.dataset.key);
});
