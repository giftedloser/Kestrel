// Run: node player-app/tests/options.cjs. Exercises the actual stage handlers without starting the app.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const html = fs.readFileSync(require('node:path').join(__dirname, '../src/stage.html'), 'utf8');
for (const [, script] of html.matchAll(/<script[^>]*>([\s\S]*?)<\/script>/g)) new vm.Script(script);
const section = (start, end) => html.slice(html.indexOf(start), html.indexOf(end, html.indexOf(start)));
const elements = new Map();
const $ = id => {
  if (!elements.has(id)) elements.set(id, { value: '', textContent: '', dataset: {}, addEventListener(event, callback) { this[event] = callback; }, remove() { this.removed = true; } });
  return elements.get(id);
};
let open = true, reloads = 0, failSave = false, payload, alertUpdates = 0;
const backend = { manifest: { host: 'saved-name', kind: 'none', files: [], version: 'test' }, hasToken: true, server: 'http://hub', ca: '', ok: true };
const classes = { contains: () => open, toggle: (_, value) => { open = value; } };
const context = vm.createContext({
  $, M: { host: 'old-name', kind: 'none' }, window: {}, location: { reload: () => reloads++ },
  document: { body: { classList: classes }, activeElement: null },
  panel: { querySelectorAll: () => [], querySelector: () => ({ focus() {} }) },
  clearInterval() {}, clearTimeout() {}, setInterval() {}, setTimeout() {},
  hideLink() {}, touch() {}, showAlert: () => alertUpdates++, esc: String,
  call: async (cmd, args) => {
    if (cmd === 'info') return structuredClone(backend);
    if (cmd === 'save_connection') {
      payload = args;
      if (failSave) throw 'Save failed';
      backend.manifest.host = args.name.trim();
      return 'Saved.';
    }
    throw new Error(cmd);
  },
});
vm.runInContext("let idle, poll, info = null, tab, joinSsid; const ITEMS = []; const draft = {};", context);
vm.runInContext(section('let pendingReload =', 'function onKey('), context);
vm.runInContext(section('function toggle(', 'panel.querySelector(\'.tabs\')'), context);
vm.runInContext(section('const ago =', '// display tab'), context);
vm.runInContext(section('async function run(', "$('autostart').addEventListener"), context);
(async () => {
  context.select('hub'); // status has not answered yet
  await context.refresh();
  assert.equal($('hub-name').value, 'saved-name');
  context.select('hub');
  assert.equal($('hub-name').value, 'saved-name');
  assert.match($('hub-token-note').textContent, /token is saved/);
  $('hub-name').value = 'renamed'; $('hub-url').value = 'http://hub'; $('hub-token').value = 'new-token';
  await context.run('save-hub');
  assert.equal(payload.name, 'renamed'); assert.equal(payload.token, 'new-token');
  assert.equal($('hub-token').value, ''); assert.equal($('p-host').textContent, 'renamed');
  context.select('hub');
  assert.equal($('hub-name').value, 'renamed');
  await context.run('save-hub');
  assert.equal(payload.name, 'renamed'); assert.equal(payload.token, '');
  failSave = true; $('hub-token').value = 'retry-token';
  $('hub-token').input();
  context.select('status'); context.select('hub');
  await context.refresh();
  assert.equal($('hub-token').value, 'retry-token');
  await context.run('save-hub');
  assert.equal($('hub-token').value, 'retry-token'); assert.equal($('hub-msg').textContent, 'Save failed');
  backend.hasToken = false;
  await context.refresh();
  assert.match($('hub-token-note').textContent, /No player token is loaded/);
  $('hub-name').value = 'unsaved-name';
  backend.manifest.alert = { level: 'emergency', title: 'Test alert' };
  context.window.kestrelReload();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(reloads, 0); assert.equal($('hub-name').value, 'unsaved-name'); assert.equal(alertUpdates, 1);
  backend.manifest.alert = null;
  await context.refresh();
  assert.equal(context.M.alert, null); assert.equal($('alert').removed, true);
  context.toggle(false);
  assert.equal(reloads, 1);
  context.window.kestrelReload();
  assert.equal(reloads, 2);
  // Browser players must surface blocked/corrupt storage and protect drafts on a hub poll too.
  let stored = null, storageBlocked = false, browserReloads = 0, browserRefreshes = 0;
  const browser = vm.createContext({
    M: { web: true, host: 'browser-screen', settings: {}, sig: 'old', poll: '/poll' },
    localStorage: {
      getItem: () => { if (storageBlocked) throw new Error('Storage blocked'); return stored; },
      setItem: (_, value) => { if (storageBlocked) throw new Error('Storage blocked'); stored = value; },
      removeItem: () => { if (storageBlocked) throw new Error('Storage blocked'); stored = null; },
    },
    location: { reload: () => browserReloads++, origin: 'http://hub' },
    Date, $, showAlert() {}, window: {}, document: { body: { classList: classes } },
    refresh: () => browserRefreshes++,
    fetch: async () => ({ ok: true, json: async () => ({ sig: 'new', alert: { title: 'Web alert' } }) }),
  });
  vm.runInContext(section('const LOCAL_KEY =', 'if (M.web) {'), browser);
  vm.runInContext(section('let pendingReload =', 'function onKey('), browser);
  await browser.webCall('set_local', { settings: { zoom: 85 } });
  assert.equal(JSON.parse(stored).zoom, 85); assert.equal(browserReloads, 1);
  storageBlocked = true;
  await assert.rejects(browser.webCall('set_local', { settings: { zoom: 95 } }), /Storage blocked/);
  assert.equal(browserReloads, 1); assert.equal(JSON.parse(stored).zoom, 85);
  await assert.rejects(browser.webCall('set_local', { settings: null }), /Storage blocked/);
  vm.runInContext('readLocal()', browser);
  assert.match(browser.M.settingsError, /Cannot read saved display settings/);
  storageBlocked = false; stored = '[]';
  assert.equal(vm.runInContext('readLocal()', browser), null);
  assert.match(browser.M.settingsError, /must be an object/);
  open = true;
  await browser.pollHub();
  assert.equal(browserReloads, 1); assert.equal(browserRefreshes, 1); assert.equal(browser.M.alert.title, 'Web alert');
  console.log('Options checks passed: rename, repeat save, token status, failed save, protected editing, live alerts, reload on close.');
  console.log('Browser checks passed: local settings, blocked writes/reset, corrupt storage, protected edits and live poll alerts.');
})().catch(error => { console.error(error); process.exitCode = 1; });
