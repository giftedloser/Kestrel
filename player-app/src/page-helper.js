// Added after page-keys.js to web pages the player serves.
(() => {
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
