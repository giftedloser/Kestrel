// Added to web pages shown on a screen, by the player and by the hub's web player. The page keeps the
// keyboard (arrows and so on), but the player's own keys go to the player: O, Menu, F1, and right-click
// open its options, and Q quits.
(() => {
  // Pages run sandboxed, away from the player and the hub, and a sandboxed page has no storage of its own.
  // Give it one that lasts until the page reloads, so scripts that expect storage still run.
  for (const name of ['localStorage', 'sessionStorage']) {
    try { void window[name]; continue; } catch { /* blocked, so stand in for it */ }
    const kept = new Map();
    Object.defineProperty(window, name, { configurable: true, value: {
      get length() { return kept.size; },
      key: (i) => [...kept.keys()][i] ?? null,
      getItem: (k) => kept.get(String(k)) ?? null,
      setItem: (k, v) => void kept.set(String(k), String(v)),
      removeItem: (k) => void kept.delete(String(k)),
      clear: () => kept.clear(),
    } });
  }

  const mine = new Set(['o', 'O', 'q', 'Q', 'ContextMenu', 'F1']);
  const tell = (key) => parent.postMessage({ kestrel: 'key', key }, '*');
  addEventListener('keydown', (e) => {
    if (!mine.has(e.key) || e.ctrlKey || e.altKey || e.metaKey || e.target.closest?.('input, textarea, select, [contenteditable]')) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    tell(e.key);
  }, true);
  addEventListener('contextmenu', (e) => {
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.button >= 0) tell('ContextMenu'); // keyboard Menu was already forwarded by keydown
  }, true);
})();
