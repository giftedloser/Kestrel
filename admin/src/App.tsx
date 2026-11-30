import { useCallback, useEffect, useRef, useState } from "react";
import { allowPlayer, connect, setOptionsPin, demoParam, existingHub, groupFingerprint, isWeb, playerToken, replaceToken, revokePlayer, setupHub, SIGNED_OUT, signOut, state, WRONG_PASSWORD, type HubState, type SetupResult } from "./hub";
import { Library } from "./Library";
import { AlertBanner, AlertComposer } from "./Alert";
import { Screens } from "./Screens";
import { ConfirmButton, Modal, Seg } from "./ui";
import { version } from "../package.json";
import lockupLight from "./brand/lockup-dark-on-light.svg";
import lockupDark from "./brand/lockup-light-on-dark.svg";
import "./App.css";

const saved = (key: string) => {
  try {
    return localStorage.getItem(key) ?? "";
  } catch {
    return "";
  }
};
const remember = (key: string, value: string) => {
  try {
    localStorage.setItem(key, value);
  } catch {}
};

const newToken = () => Array.from(crypto.getRandomValues(new Uint8Array(18)), (b) => b.toString(16).padStart(2, "0")).join("");

/** Makes this PC the hub, then signs in to it. Ends on the address and token the screens need. */
function SetupHub({ onClose, onConnected }: { onClose: () => void; onConnected: (s: HubState, url: string) => void }) {
  const [data, setData] = useState("C:\\Kestrel");
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [token, setToken] = useState(newToken);
  const [port, setPort] = useState("8443");
  const [cert, setCert] = useState("");
  const [key, setKey] = useState("");
  const [http, setHttp] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<{ url: string; hub: HubState; fingerprint: string } | null>(null);
  const [copied, setCopied] = useState("");
  const [existing, setExisting] = useState<number | null>(null);
  const [checkedData, setCheckedData] = useState("");
  const [updated, setUpdated] = useState<SetupResult | null>(null);
  useEffect(() => {
    let live = true;
    setCheckedData("");
    existingHub(data).then((port) => {
      if (!live) return;
      setExisting(port);
      setCheckedData(data);
    }, (e) => { if (live) setError(String(e)); });
    return () => { live = false; };
  }, [data]);

  // A hub is already set up in this folder: install this version and keep its password, token, and screens.
  async function update() {
    if (checkedData !== data) return;
    if (/^[A-Za-z]:[\\/]*(?:\.[\\/]*)?$/.test(data.trim())) return setError("Choose a folder below the drive root, like C:\\Kestrel.");
    setBusy(true);
    setError("");
    try {
      const result = await setupHub(data.trim(), "", "", 0, "", "", true);
      remember("url", result.url);
      if (result.ca) remember("caPath", result.ca);
      setUpdated(result);
    } catch (err) {
      setError(String(err));
    }
    setBusy(false);
  }

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (checkedData !== data) return;
    if (/^[A-Za-z]:[\\/]*(?:\.[\\/]*)?$/.test(data.trim())) return setError("Choose a folder below the drive root, like C:\\Kestrel.");
    if (existing) return update();
    if (!/^[A-Za-z]:\\/.test(data.trim())) return setError("Choose a folder on this PC, like C:\\Kestrel or D:\\Kestrel.");
    if (password.length < 8) return setError("Use an admin password of at least 8 characters.");
    if (password !== confirm) return setError("The two passwords don't match.");
    const n = Number(port.trim().split(":").pop()?.replace(/\D/g, "")); // accepts a pasted address like http://host:8443
    if (!Number.isInteger(n) || n < 1024 || n > 65535) return setError("Use a port from 1024 to 65535. 8443 is a good choice.");
    setBusy(true);
    setError("");
    try {
      const { url, ca, fingerprint } = await setupHub(data.trim(), password, token, n, http ? "" : cert.trim(), http ? "" : key.trim(), false, http);
      const caPath = ca || (http ? "" : cert.trim());
      const hub = await connect(url, password, caPath);
      remember("url", url);
      remember("caPath", caPath);
      setDone({ url, hub, fingerprint });
    } catch (err) {
      setError(String(err));
      setBusy(false);
    }
  }

  const copy = (what: string, text: string) => navigator.clipboard.writeText(text).then(() => setCopied(what), () => {});

  if (updated)
    return (
      <Modal title="Hub updated" onClose={onClose}>
        <div className="modal-body">
          <p className="copy-sm muted">The hub is running this version of Kestrel. Its password, player token, screens, and content are the same as before.</p>
          <div className="field">
            <span>Hub address</span>
            <div className="copy-row"><code>{updated.url}</code></div>
          </div>
          {updated.fingerprint && (
            <div className="field">
              <span>Certificate fingerprint</span>
              <div className="copy-row"><code>{groupFingerprint(updated.fingerprint)}</code></div>
            </div>
          )}
          {updated.url.startsWith("http:") && <p className="notice">This hub still uses plain HTTP, as it was set up. Passwords and player tokens cross the network unencrypted.</p>}
          <div className="modal-actions">
            <button className="btn primary" onClick={onClose}>Sign in</button>
          </div>
        </div>
      </Modal>
    );

  if (done)
    return (
      <Modal title="This PC is the hub" onClose={() => onConnected(done.hub, done.url)}>
        <div className="modal-body">
          <p className="copy-sm muted">The hub starts with Windows and keeps running when this window is closed. Screens need these. Keep the token somewhere safe.</p>
          <div className="field">
            <span>Hub address</span>
            <div className="copy-row"><code>{done.url}</code><button className="btn sm" onClick={() => copy("url", done.url)}>{copied === "url" ? "Copied" : "Copy"}</button></div>
          </div>
          <div className="field">
            <span>Player token</span>
            <div className="copy-row"><code>{token}</code><button className="btn sm" onClick={() => copy("token", token)}>{copied === "token" ? "Copied" : "Copy"}</button></div>
          </div>
          {done.fingerprint && (
            <div className="field">
              <span>Certificate fingerprint <em>screens enter this under Hub certificate</em></span>
              <div className="copy-row"><code>{groupFingerprint(done.fingerprint)}</code><button className="btn sm" onClick={() => copy("fingerprint", done.fingerprint)}>{copied === "fingerprint" ? "Copied" : "Copy"}</button></div>
            </div>
          )}
          {!done.fingerprint && done.url.startsWith("http:") && <p className="notice">This hub uses plain HTTP. Passwords and player tokens cross the network unencrypted.</p>}
          <div className="modal-actions">
            <button className="btn primary" onClick={() => onConnected(done.hub, done.url)}>Open Kestrel</button>
          </div>
        </div>
      </Modal>
    );

  return (
    <Modal title="Set up this PC as the hub" onClose={onClose}>
      <form className="modal-body" onSubmit={submit} noValidate>
        <p className="copy-sm muted">Use a PC or server that's always on. It holds the library and tells every screen what to show. Windows asks for permission once.</p>
        <label className="field">
          <span>Data folder</span>
          <input value={data} onChange={(e) => { setData(e.target.value); setError(""); }} spellCheck={false} />
        </label>
        {!existing && <p className="hint">Use a new or empty folder. Setup installs the hub in Program Files, runs it as the Local Service account, and limits this folder to administrators and the hub.</p>}
        {existing ? (
          <p className="notice">This folder already has a hub, on port {existing}. Update it to this version of Kestrel. Its password, player token, screens, and content stay as they are.</p>
        ) : (<>
        <div className="two">
          <label className="field">
            <span>Admin password</span>
            <input type="password" value={password} onChange={(e) => { setPassword(e.target.value); setError(""); }} autoFocus />
          </label>
          <label className="field">
            <span>Confirm password</span>
            <input type="password" value={confirm} onChange={(e) => { setConfirm(e.target.value); setError(""); }} />
          </label>
        </div>
        <div className="field">
          <span>Player token <em>screens use this to connect</em></span>
          <div className="copy-row"><code>{token}</code><button type="button" className="btn sm" onClick={() => setToken(newToken())}>New token</button></div>
        </div>
        <label className="field">
          <span>Port</span>
          <input value={port} onChange={(e) => setPort(e.target.value)} inputMode="numeric" />
        </label>
        <details className="more" open={http || !!cert}>
          <summary>Certificate <em>Kestrel makes one unless you choose your own</em></summary>
          <div className="more-body">
            <p className="hint">The hub uses HTTPS. Choose a certificate only if your network has its own certificate authority.</p>
            <label className="field">
              <span>Certificate file (.pem)</span>
              <input value={cert} onChange={(e) => setCert(e.target.value)} placeholder="C:\Certificates\hub.pem" spellCheck={false} disabled={http} />
            </label>
            <label className="field">
              <span>Key file (.pem)</span>
              <input value={key} onChange={(e) => setKey(e.target.value)} placeholder="C:\Certificates\hub.key" spellCheck={false} disabled={http} />
            </label>
            <label className="check">
              <input type="checkbox" checked={http} onChange={(e) => setHttp(e.target.checked)} /> Use plain HTTP instead
            </label>
            {http && <p className="notice">Not recommended. On plain HTTP, the admin password and player token cross the network unencrypted, and anyone on the same network, including guest Wi-Fi, can read them or point screens elsewhere.</p>}
          </div>
        </details>
        </>)}
        {error && <p className="error" role="alert">{error}</p>}
        <div className="modal-actions">
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button className="btn primary" disabled={busy || checkedData !== data}>{busy ? (existing ? "Updating…" : "Setting up…") : checkedData !== data ? "Checking folder…" : existing ? "Update hub" : "Set up hub"}</button>
        </div>
      </form>
    </Modal>
  );
}

function Connect({ onConnected }: { onConnected: (s: HubState, url: string) => void }) {
  const [url, setUrl] = useState(saved("url") || "https://");
  const [caPath, setCaPath] = useState(saved("caPath"));
  const [password, setPassword] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [settingUp, setSettingUp] = useState(demoParam("open") === "setup");

  useEffect(() => {
    if (demoParam("demo") !== null && demoParam("open") !== "setup") connect("https://signage-hub:8443", "demo", "").then((s) => onConnected(s, "https://signage-hub:8443"));
    // In a browser, a sign-in from earlier may still be good.
    if (isWeb) state().then((s) => onConnected(s, location.origin), () => {});
  }, []);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (!isWeb && !/^https?:\/\/.+/.test(url.trim())) return setError("Enter the hub address, like https://signage-hub:8443.");
    if (!password) return setError("Enter the admin password.");
    setBusy(true);
    setError("");
    try {
      const s = await connect(url, password, caPath);
      if (isWeb) return onConnected(s, location.origin);
      remember("url", url.trim());
      remember("caPath", caPath.trim());
      onConnected(s, url.trim());
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="connect">
      <aside className="connect-brand">
        <img src={lockupDark} alt="Kestrel" height="28" />
        <p className="connect-tagline">Every screen, one place.</p>
        <p className="mono meta">v{version}</p>
      </aside>
      <form onSubmit={submit} className="connect-card" noValidate>
        <h1 className="page-title">Sign in</h1>
        <p className="copy-sm muted">{isWeb ? `Manage the screens on ${location.host}.` : "Sign in to your hub to manage your screens."}</p>
        {!isWeb && (
          <label className="field">
            <span>Hub address</span>
            <input value={url} onChange={(e) => { setUrl(e.target.value); setError(""); }} placeholder="https://signage-hub:8443" autoFocus spellCheck={false} />
          </label>
        )}
        <label className="field">
          <span>Admin password</span>
          <input type="password" value={password} onChange={(e) => { setPassword(e.target.value); setError(""); }} autoFocus={isWeb} />
        </label>
        {!isWeb && (
          <details className="more" open={!!caPath}>
            <summary>Hub certificate <em>for a hub that made its own</em></summary>
            <div className="more-body">
              <label className="field">
                <span>Fingerprint or CA file</span>
                <input value={caPath} onChange={(e) => setCaPath(e.target.value)} placeholder="Fingerprint, or C:\Program Files\Kestrel\kestrel-ca.pem" spellCheck={false} />
              </label>
              <p className="hint">The fingerprint is in Settings in any signed-in Kestrel Admin. On the hub PC the CA file is in C:\Program Files\Kestrel.</p>
            </div>
          </details>
        )}
        {error && <p className="error" role="alert">{error}</p>}
        <button className="btn primary block" disabled={busy}>{busy ? "Signing in…" : "Sign in"}</button>
        {!isWeb && (
          <p className="copy-sm muted center">
            First time? <button type="button" className="link" onClick={() => setSettingUp(true)}>Set up this PC as the hub</button>
          </p>
        )}
      </form>
      {settingUp && <SetupHub onClose={() => setSettingUp(false)} onConnected={onConnected} />}
    </main>
  );
}

type View = "screens" | "library";
type Theme = "system" | "light" | "dark";

/** Light, dark, or follow Windows. Remembered on this computer. */
function applyTheme(t: Theme) {
  if (t === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = t;
  try {
    localStorage.setItem("kestrel-theme", t);
  } catch {
    /* private window: this session only */
  }
}
applyTheme((saved("kestrel-theme") as Theme) || "system");

/** The token screens connect with: shown on request, copied, or replaced. */
function PlayerToken() {
  const [token, setToken] = useState<string | null | undefined>();
  const [error, setError] = useState("");
  const [copied, setCopied] = useState(false);
  const [busy, setBusy] = useState(false);
  const load = async (replace = false) => {
    if (busy) return;
    setBusy(true);
    setError("");
    setCopied(false);
    try { setToken(await (replace ? replaceToken() : playerToken())); }
    catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };
  return (
    <div className="field">
      <span>Player token <em>screens use this to connect</em></span>
      {token ? (
        <div className="copy-row">
          <code>{token}</code>
          <button type="button" className="btn sm" disabled={busy} onClick={() => navigator.clipboard.writeText(token).then(() => setCopied(true), () => {})}>{copied ? "Copied" : "Copy"}</button>
        </div>
      ) : token === null ? (
        <p className="hint">This hub was set up before Kestrel kept its token, so it can't show it. Make a new one to see it, then enter it on each screen.</p>
      ) : (
        <div><button type="button" className="btn sm" disabled={busy} onClick={() => load()}>Show token</button></div>
      )}
      {token !== undefined && (
        <div><ConfirmButton className="link" label="Make a new token" confirm="Click again. Screens with their own token keep working. The rest need the new one." disabled={busy} onConfirm={() => load(true)} /></div>
      )}
      {error && <p className="error">{error}</p>}
    </div>
  );
}

const PAIRING = { own: "Own token", shared: "Shared token", pairing: "Pairing", revoked: "Revoked" } as const;

/** Each screen's token: its own once it pairs, the shared one until then. Revoke cuts one screen off. */
function ScreenTokens({ hub, refresh }: { hub: HubState; refresh: () => Promise<void> }) {
  const [error, setError] = useState("");
  const [busy, setBusy] = useState("");
  const screens = hub.players.filter((p) => p.player !== "web");
  const run = async (host: string, action: (host: string) => Promise<unknown>) => {
    setBusy(host);
    setError("");
    try { await action(host); await refresh(); }
    catch (e) { setError(String(e)); }
    finally { setBusy(""); }
  };
  if (!screens.length) return null;
  return (
    <div className="field">
      <span>Screen tokens <em>each screen gets its own token when it connects</em></span>
      <div className="token-list">
        {screens.map((p) => (
          <div className="token-row" key={p.host}>
            <span className="mono">{p.label || p.host}</span>
            <span className={p.pairing === "revoked" ? "bad" : "muted"}>{PAIRING[p.pairing ?? "shared"]}</span>
            {p.pairing === "revoked" ? (
              <button type="button" className="btn sm" disabled={!!busy} onClick={() => run(p.host, allowPlayer)}>Allow pairing</button>
            ) : (
              <ConfirmButton className="btn sm" label="Revoke" confirm="Click again to revoke" disabled={!!busy} onConfirm={() => run(p.host, revokePlayer)} />
            )}
          </div>
        ))}
      </div>
      <p className="hint">A revoked screen stops getting content until you allow it to pair again. A screen that lost its token, after a reinstall for example, needs Revoke and then Allow pairing.</p>
      {error && <p className="error">{error}</p>}
    </div>
  );
}

/** A PIN for the options panel on every screen, so a passer-by with the remote can't repoint a screen. */
function OptionsPin({ hub, refresh }: { hub: HubState; refresh: () => Promise<void> }) {
  const [pin, setPin] = useState("");
  const [error, setError] = useState("");
  const [saved, setSaved] = useState("");
  const [busy, setBusy] = useState(false);
  const save = async (value: string) => {
    if (value && !/^\d{4,8}$/.test(value)) return setError("Use 4 to 8 digits, so it can be typed on a TV remote.");
    setBusy(true);
    setError("");
    setSaved("");
    try {
      await setOptionsPin(value);
      await refresh();
      setPin("");
      setSaved(value ? "PIN set. Screens ask for it from their next check-in." : "PIN removed.");
    } catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };
  return (
    <div className="field">
      <span>Screen options PIN <em>{hub.options_pin ? "set" : "off"}</em></span>
      <div className="copy-row">
        <input type="password" inputMode="numeric" autoComplete="new-password" maxLength={8} value={pin} placeholder={hub.options_pin ? "New PIN" : "4 to 8 digits"} onChange={(e) => { setPin(e.target.value); setError(""); setSaved(""); }} />
        <button type="button" className="btn sm" disabled={busy || !pin} onClick={() => save(pin)}>{hub.options_pin ? "Change" : "Set PIN"}</button>
        {hub.options_pin && <ConfirmButton className="btn sm" label="Remove" confirm="Click again to remove" disabled={busy} onConfirm={() => save("")} />}
      </div>
      <p className="hint">Screens ask for this PIN before opening their options panel, where the hub connection can be changed. They check it themselves, so it holds while the hub is down.</p>
      {saved && <p className="hint">{saved}</p>}
      {error && <p className="error">{error}</p>}
    </div>
  );
}

function Settings({ url, hub, refresh, onClose, onSignOut }: { url: string; hub: HubState; refresh: () => Promise<void>; onClose: () => void; onSignOut: () => void }) {
  const [theme, setTheme] = useState<Theme>((saved("kestrel-theme") as Theme) || "system");
  return (
    <Modal title="Settings" onClose={onClose}>
      <div className="modal-body">
        <Seg label="Theme" value={theme} onChange={(t) => { setTheme(t); applyTheme(t); }} options={[["system", "Match Windows"], ["light", "Light"], ["dark", "Dark"]]} />
        <div className="field">
          <span>Hub</span>
          <p className="copy-sm">{url}</p>
        </div>
        {hub.fingerprint ? (
          <div className="field">
            <span>Certificate fingerprint <em>screens enter this under Hub certificate</em></span>
            <div className="copy-row"><code>{groupFingerprint(hub.fingerprint)}</code><button type="button" className="btn sm" onClick={() => navigator.clipboard.writeText(hub.fingerprint ?? "").catch(() => {})}>Copy</button></div>
            <p className="hint">For a USB stick or a Raspberry Pi, the CA file is at {url}/kestrel-ca.pem, and on the hub PC in C:\Program Files\Kestrel.</p>
          </div>
        ) : hub.https === false ? (
          <p className="notice">This hub uses plain HTTP. To move it to HTTPS, set it up again in a new data folder.</p>
        ) : null}
        <PlayerToken />
        <ScreenTokens hub={hub} refresh={refresh} />
        <OptionsPin hub={hub} refresh={refresh} />
        <p className="hint">Kestrel {version}</p>
        <div className="modal-actions">
          <button type="button" className="btn" onClick={onSignOut}>Sign out</button>
          <button type="button" className="btn primary" onClick={onClose}>Done</button>
        </div>
      </div>
    </Modal>
  );
}

function Shell({ initial, url, onSignOut }: { initial: HubState; url: string; onSignOut: () => void }) {
  const [hub, setHub] = useState(initial);
  const [view, setView] = useState<View>(demoParam("view") === "library" ? "library" : "screens");
  const [lost, setLost] = useState(false);
  const [composing, setComposing] = useState(demoParam("open") === "alert");
  const [settings, setSettings] = useState(false);
  const [toast, setToast] = useState<{ text: string; err?: boolean } | null>(null);
  const toastTimer = useRef<number>(undefined);

  const say = useCallback((text: string, err = false) => {
    setToast({ text, err });
    clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), err ? 8000 : 5000);
  }, []);

  const signOutRef = useRef(onSignOut);
  signOutRef.current = onSignOut;
  const mounted = useRef(true);
  const refreshSeq = useRef(0);
  const refreshApplied = useRef(0);
  const refresh = useCallback(async () => {
    const seq = ++refreshSeq.current;
    try {
      const next = await state();
      if (!mounted.current || seq < refreshApplied.current) return;
      refreshApplied.current = seq;
      setHub(next);
      setLost(false);
    } catch (e) {
      if (!mounted.current || seq < refreshApplied.current) return;
      refreshApplied.current = seq;
      // An expired session or a changed password goes back to sign-in; anything else is the network.
      if (e === SIGNED_OUT || e === WRONG_PASSWORD) signOutRef.current();
      else setLost(true);
    }
  }, []);

  useEffect(() => {
    mounted.current = true;
    const t = setInterval(refresh, 5000);
    return () => { mounted.current = false; clearInterval(t); };
  }, [refresh]);

  return (
    <>
      <header className="bar">
        <div className="bar-start">
          <span className="logo" aria-label="Kestrel">
            <img className="logo-light" src={lockupLight} alt="" height="24" />
            <img className="logo-dark" src={lockupDark} alt="" height="24" />
          </span>
          <nav className="tabs" aria-label="Sections">
            {(["screens", "library"] as View[]).map((v) => (
              <button key={v} aria-current={view === v ? "page" : undefined} onClick={() => setView(v)}>
                {v === "screens" ? "Screens" : "Library"}
              </button>
            ))}
          </nav>
        </div>
        <div className="bar-actions">
        <button className="btn alert-btn" onClick={() => setComposing(true)}>Message on screens</button>
        <button className="icon-btn settings-btn" aria-label="Settings" title="Settings" onClick={() => setSettings(true)}>
          <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true"><path d="M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" stroke="currentColor" strokeWidth="1.6" fill="none" strokeLinecap="round" strokeLinejoin="round" /></svg>
        </button>
        </div>
      </header>
      {settings && <Settings url={url} hub={hub} refresh={refresh} onClose={() => setSettings(false)} onSignOut={onSignOut} />}
    <div className="app">

      <AlertBanner hub={hub} refresh={refresh} say={say} />
      {composing && <AlertComposer hub={hub} onClose={() => setComposing(false)} refresh={refresh} say={say} />}
      {hub.https === false && <div className="banner" role="alert">This hub uses plain HTTP. The admin password and player tokens cross the network unencrypted, so anyone on the same network can read them. Use it only on a network you trust.</div>}
      {lost && <div className="banner" role="alert">Can't reach the hub at {url}. Screens keep showing their current content. Retrying every 5 seconds.</div>}

      {view === "screens" ? <Screens hub={hub} refresh={refresh} say={say} onLibrary={() => setView("library")} /> : <Library hub={hub} refresh={refresh} say={say} />}


      <div className={`toast ${toast ? "show" : ""} ${toast?.err ? "err" : ""}`} role="status" aria-live="polite">
        {toast?.text}
      </div>
    </div>
    </>
  );
}

export default function App() {
  const [session, setSession] = useState<{ hub: HubState; url: string } | null>(null);
  return session ? (
    <Shell initial={session.hub} url={session.url} onSignOut={() => signOut().finally(() => setSession(null))} />
  ) : (
    <Connect onConnected={(hub, url) => setSession({ hub, url })} />
  );
}
