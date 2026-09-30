// Added to web pages the player serves. The page keeps the keyboard (arrows and so on), but the
// player's own keys go to the player: O, Menu, F1, and right-click open its options, and Q quits.
(() => {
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

  // Some APIs don't allow browser requests from other sites (no CORS headers). When a plain GET to
  // one fails that way, ask the player to fetch it instead.
  const direct = window.fetch.bind(window);
  window.fetch = async (input, init = {}) => {
    const signal = init.signal !== undefined ? init.signal : input instanceof Request ? input.signal : undefined;
    try {
      return await direct(input, init);
    } catch (err) {
      const url = new URL(typeof input === 'string' || input instanceof URL ? input : input.url, location.href);
      const method = (init.method || (input instanceof Request ? input.method : 'GET')).toUpperCase();
      if (signal?.aborted || err?.name === 'AbortError' || method !== 'GET' || url.origin === location.origin || !/^https?:$/.test(url.protocol)) throw err;
      return direct('/__kestrel/relay?url=' + encodeURIComponent(url.href), { signal });
    }
  };
})();
