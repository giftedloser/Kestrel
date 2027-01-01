import { invoke } from "@tauri-apps/api/core";

export type Resolution = "1280x720" | "1920x1080" | "2560x1440" | "3840x2160";
export type Settings = { fit: "fit" | "fill" | "stretch"; rotate: 0 | 90 | 180 | 270; loop: boolean; interval: number; resolution: Resolution; zoom: number };
/** A time slot: days (0 is Monday), start and end as HH:MM, and what to show. */
export type Slot = { days: number[]; start: string; end: string; content: string; release?: string };
export type Player = {
  host: string;
  label?: string;
  location?: string;
  group?: string;
  online: boolean;
  synced: boolean;
  seen?: number;
  ip?: string;
  uptime?: number;
  content?: string;
  release?: string;
  version?: string | null;
  history?: { release: string; content: string }[];
  settings: Settings;
  schedule: Slot[];
  showing_content?: string | null;
  shot_at?: number;
  override?: boolean;
  player?: string;
  web_code?: string;
  /** own: the screen uses the token the hub issued to it. shared: it still uses the shared token.
   *  pairing: a token was issued and the screen hasn't used it yet. revoked: refused until allowed again. */
  pairing?: "own" | "shared" | "pairing" | "revoked";
};
export type Level = "info" | "warning" | "emergency";
export type Alert = { id: string; title: string; text: string; level: Level; group: string; at: number };
/** https is false for a hub on plain HTTP. fingerprint identifies the CA the hub made for its own certificate. */
export type HubState = { players: Player[]; content: string[]; now: number; alert?: Alert | null; https?: boolean; fingerprint?: string | null; options_pin?: boolean };
/** A built-in message slide, stored in a playlist as a small .slide JSON file. */
export type Slide = { title: string; text: string; background: string; color: string; align: "center" | "left"; clock: boolean; logo?: string; backgroundImage?: string };
/** playlist.json: play order and per-item seconds. Items it doesn't list play after, in filename order. */
export type PlaylistPlan = { items: { file: string; seconds?: number }[] };
export type Item = { name: string; kind: "page" | "playlist"; files: number; bytes: number; modified: number; media: string[]; used_by: string[] };
export type Action = "push" | "reload" | "rollback" | "forget";
export type Upload = { path: string; data: string };

const inTauri = "__TAURI_INTERNALS__" in window;
/** Served by the hub at /admin/ and running in a browser, rather than in the desktop app. */
export const isWeb = !inTauri && !import.meta.env.DEV;
/** The hub's address, for building web player links. */
export let hubUrl = isWeb ? location.origin : "";

// The browser admin talks to its own hub with a session cookie. The X-Kestrel header marks requests
// as coming from this page, since other sites can't add custom headers to requests they send here.
const WEB_HEADERS = { "Content-Type": "application/json", "X-Kestrel": "1" };
/** What a call throws when the browser session has expired. */
export const SIGNED_OUT = "Signed out. Sign in again.";
/** What the hub says to a wrong password, from the desktop app (admin/src-tauri/src/lib.rs) and the browser sign-in. */
export const WRONG_PASSWORD = "Wrong password.";
async function webCall<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  if (cmd === "connect") {
    const r = await fetch("/api/login", { method: "POST", headers: WEB_HEADERS, body: JSON.stringify({ password: args.password }) });
    if (!r.ok) throw (await r.json().catch(() => ({})))?.error || (r.status === 401 ? WRONG_PASSWORD : `Couldn't sign in (${r.status}).`);
    return webCall<T>("api", { path: "/api/state" });
  }
  if (cmd === "api" || cmd === "api_bytes") {
    const body = args.body;
    const r = await fetch(String(args.path), { method: body ? "POST" : "GET", headers: WEB_HEADERS, body: body ? JSON.stringify(body) : undefined, credentials: "same-origin" });
    if (r.status === 401) throw SIGNED_OUT;
    if (cmd === "api_bytes") {
      if (!r.ok) throw r.status === 404 ? "missing" : `Can't load that file (${r.status}).`;
      return (await r.arrayBuffer()) as T;
    }
    const json = await r.json().catch(() => null);
    if (!r.ok) throw json?.error || r.statusText;
    return json as T;
  }
  throw "This needs the Kestrel Admin app.";
}

// ponytail: outside Tauri in dev (plain `npm run dev` in a browser) the UI runs against fake data so it can be previewed.
async function call<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  if (inTauri) return invoke<T>(cmd, args);
  if (isWeb) return webCall<T>(cmd, args);
  if (!import.meta.env.DEV) throw "Kestrel Admin didn't start correctly."; // also keeps the made-up data out of real builds
  return (await import("./demo")).demo<T>(cmd, args);
}

const post = <T = unknown>(path: string, body: object) => call<T>("api", { path, body });

export async function connect(url: string, password: string, caPath: string) {
  const state = await call<HubState>("connect", { url, password, caPath });
  if (!isWeb) hubUrl = url.trim().replace(/\/+$/, "");
  return state;
}
export const signOut = () => (isWeb ? fetch("/api/logout", { method: "POST", headers: WEB_HEADERS }).then(() => {}) : Promise.resolve());
export const webCode = (host: string, reset = false) => post<{ code: string }>("/api/webcode", { host, reset }).then((r) => r.code);
export const state = () => call<HubState>("api", { path: "/api/state" });
export const act = (action: Action, host: string, content?: string) => post(`/api/${action}`, { host, content });
export const addScreen = (host: string, label: string, location: string, group: string) => post("/api/add", { host, label, location, group });
export const editScreen = (host: string, fields: { label?: string; location?: string; group?: string; settings?: Settings; schedule?: Slot[] }) =>
  post("/api/edit", { host, ...fields });
/** The player token screens connect with, or null if this hub only kept its hash. */
export const playerToken = () => call<{ token: string | null }>("api", { path: "/api/token" }).then((r) => r.token);
/** Replaces the player token. Every screen needs the new one. */
export const replaceToken = () => post<{ token: string }>("/api/token", {}).then((r) => r.token);
/** Sets the PIN that every screen's options panel asks for, or removes it with "". */
export const setOptionsPin = (pin: string) => post("/api/options-pin", { pin });
/** Revoke a screen: its own token stops working and the shared token can't pair it again. */
export const revokePlayer = (host: string) => post("/api/player-token/revoke", { host });
/** Let a revoked screen pair again with the shared token. */
export const allowPlayer = (host: string) => post("/api/player-token/allow", { host });
export const requestScreenshot = (host: string) => post("/api/screenshot", { host });
/** Sets up or updates the hub on this PC. ca is the CA file the admin app can trust; fingerprint is what screens enter. */
export type SetupResult = { url: string; ca: string; fingerprint: string };
export const setupHub = (data: string, password: string, token: string, port: number, cert: string, key: string, update = false, http = false) =>
  call<SetupResult>("setup_hub", { data, password, token, port, cert, key, update, http });
/** A fingerprint in groups of four, easier to read aloud and type on a remote. */
export const groupFingerprint = (f: string) => f.replace(/(.{4})(?=.)/g, "$1 ");
/** The port of a hub already set up in this data folder, or null. Desktop app only. */
export const existingHub = (data: string) => (inTauri ? invoke<number | null>("existing_hub", { data }) : Promise.resolve(null));

/** The latest screenshot from a screen, as an object URL. Refetched when shot_at changes. */
const shots = new Map<string, { at: number; url: Promise<string> }>();
export function screenshot(host: string, at: number): Promise<string> {
  const cached = shots.get(host);
  if (cached?.at === at) return cached.url;
  cached?.url.then(URL.revokeObjectURL, () => {});
  const url = call<ArrayBuffer>("api_bytes", { path: `/api/shot?host=${encodeURIComponent(host)}` }).then((b) => URL.createObjectURL(new Blob([b], { type: "image/jpeg" })));
  shots.set(host, { at, url });
  return url;
}

export const sendAlert = (alert: { title: string; text: string; level: Level; group: string }) => post("/api/alert", alert);
export const clearAlert = () => post("/api/alert/clear", {});

/** A small text file from the library (a slide, a link, or playlist.json), parsed as JSON. Null if it isn't there. */
export async function readJson<T>(name: string, file: string): Promise<T | null> {
  try {
    const bytes = await call<ArrayBuffer>("api_bytes", { path: `/api/content/file?name=${encodeURIComponent(name)}&path=${encodeURIComponent(file)}` });
    return JSON.parse(new TextDecoder().decode(bytes)) as T;
  } catch (e) {
    if (e === "missing") return null;
    throw e;
  }
}
export const uploadId = () => Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("");
export const jsonUpload = (path: string, value: unknown): Upload => ({ path, data: btoa(unescape(encodeURIComponent(JSON.stringify(value)))) });

export const library = () => call<{ items: Item[] }>("api", { path: "/api/library" }).then((r) => r.items);
export const putContent = (name: string, files: Upload[], replace: boolean, create = false) => post<{ name: string }>("/api/content/put", { name, files, replace, create });
export const deleteContent = (name: string) => post("/api/content/delete", { name });
export const removeFile = (name: string, path: string) => post("/api/content/remove-file", { name, path });

const previews = new Map<string, { url: Promise<string>; users: number }>();
const previewChanges = new EventTarget();
export const watchPreviews = (name: string, changed: () => void) => {
  const listener = (e: Event) => { if ((e as CustomEvent<string>).detail === name) changed(); };
  previewChanges.addEventListener("change", listener);
  return () => previewChanges.removeEventListener("change", listener);
};
const previewId = (name: string, file: string) => JSON.stringify([name, file]);
/** Acquire a file preview. Each mounted consumer releases it on cleanup. */
export function preview(name: string, file: string): Promise<string> {
  const key = previewId(name, file);
  let entry = previews.get(key);
  if (!entry) {
    const path = `/api/content/file?name=${encodeURIComponent(name)}&path=${encodeURIComponent(file)}`;
    const type = /\.svg$/i.test(file) ? "image/svg+xml" : /\.webm$/i.test(file) ? "video/webm" : /\.mp4$/i.test(file) ? "video/mp4" : "";
    const url = call<ArrayBuffer>("api_bytes", { path }).then((b) => URL.createObjectURL(new Blob([b], type ? { type } : {})));
    entry = { url, users: 0 };
    previews.set(key, entry);
    url.catch(() => { if (previews.get(key)?.url === url) previews.delete(key); });
  }
  entry.users++;
  return entry.url;
}
export function releasePreview(name: string, file: string, url: Promise<string>) {
  const key = previewId(name, file);
  const entry = previews.get(key);
  if (entry?.url === url && --entry.users === 0) {
    previews.delete(key);
    url.then(URL.revokeObjectURL, () => {});
  }
}
/** Request a current key each time, including after edits or hub restarts. */
export async function pageUrl(name: string) {
  if (import.meta.env.DEV && !inTauri) return (await import("./demo")).demoPage(name);
  const { key } = await call<{ key: string }>("api", { path: "/api/preview-key" });
  const at = `/${key}/${encodeURIComponent(name)}/index.html`;
  const url = inTauri ? (navigator.userAgent.includes("Windows") ? "http://kestrel-preview.localhost" : "kestrel-preview://localhost") + at : `/preview${at}`;
  return `${url}?v=${Date.now()}`;
}
export const forgetPreviews = (name: string) => {
  for (const [k, entry] of previews) {
    if ((JSON.parse(k) as string[])[0] === name) {
      previews.delete(k);
      entry.url.then(URL.revokeObjectURL, () => {});
    }
  }
  previewChanges.dispatchEvent(new CustomEvent("change", { detail: name }));
};

/** Files dropped from Explorer, with everything inside any dropped folder. Call it during the drop event. */
export async function droppedFiles(data: DataTransfer): Promise<{ list: File[]; folder: boolean }> {
  const files = [...data.files];
  const entries = [...data.items].map((i) => i.webkitGetAsEntry?.()).filter((e): e is FileSystemEntry => !!e);
  if (!entries.some((e) => e.isDirectory)) return { list: files, folder: false };
  const list: File[] = [];
  // Paths read like a chosen folder's: "folder/sub/file". Loose items dropped together share one made-up folder.
  const top = entries.length === 1 ? "" : "dropped";
  const walk = async (entry: FileSystemEntry): Promise<void> => {
    if (entry.isFile) {
      const file = await new Promise<File>((ok, no) => (entry as FileSystemFileEntry).file(ok, no));
      Object.defineProperty(file, "webkitRelativePath", { value: top + entry.fullPath.slice(top ? 0 : 1) });
      list.push(file);
      return;
    }
    const reader = (entry as FileSystemDirectoryEntry).createReader();
    for (;;) { // it hands over 100 at a time
      const some = await new Promise<FileSystemEntry[]>((ok, no) => reader.readEntries(ok, no));
      if (!some.length) return;
      for (const e of some) await walk(e);
    }
  };
  for (const e of entries) await walk(e);
  return { list, folder: true };
}

export async function readFiles(list: File[], fromFolder: boolean): Promise<Upload[]> {
  return Promise.all(
    [...list].map(
      (f) =>
        new Promise<Upload>((resolve, reject) => {
          const r = new FileReader();
          r.onload = () => {
            // A folder upload arrives as "folder/sub/file"; keep the path inside the chosen folder.
            const path = fromFolder ? f.webkitRelativePath.split("/").slice(1).join("/") : f.name;
            resolve({ path, data: String(r.result).split(",", 2)[1] ?? "" });
          };
          r.onerror = () => reject(new Error(`Couldn't read ${f.name}.`));
          r.readAsDataURL(f);
        }),
    ),
  );
}

/** Dev-only URL switches (like ?demo&view=library) that stage the UI for the user guide screenshots. */
export const demoParam = (key: string): string | null => (import.meta.env.DEV ? new URLSearchParams(location.search).get(key) : null);
